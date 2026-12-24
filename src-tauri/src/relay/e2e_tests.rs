//! M3 端到端测试：经过本地 new-api 的流式聊天，默认忽略。
//! 先跑 .tools/scripts/e2e_m2_setup.sh 和 e2e_m3_setup.sh（测试渠道指向本测试启动的假上游 127.0.0.1:3399）。

use std::time::Duration;

use reqwest::Client;
use reqwest::header::AUTHORIZATION;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_util::sync::CancellationToken;

use super::chat::{ChatEvent, ChatMessage, ErrorKind};
use super::{send_chat, token};
use crate::auth::e2e_tests::{Browser, desktop_login, env, web_login};
use crate::auth::{AuthState, session};
use crate::{http, secrets};

/// 读一个 HTTP 请求，返回 JSON 请求体
async fn read_request(sock: &mut tokio::net::TcpStream) -> Option<Value> {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 8192];
    let header_end = loop {
        let n = sock.read(&mut tmp).await.ok().filter(|n| *n > 0)?;
        buf.extend_from_slice(&tmp[..n]);
        if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break p + 4;
        }
    };
    let head = String::from_utf8_lossy(&buf[..header_end]).to_ascii_lowercase();
    let len: usize = head
        .lines()
        .find_map(|l| l.strip_prefix("content-length:"))
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0);
    while buf.len() < header_end + len {
        let n = sock.read(&mut tmp).await.ok().filter(|n| *n > 0)?;
        buf.extend_from_slice(&tmp[..n]);
    }
    serde_json::from_slice(&buf[header_end..header_end + len]).ok()
}

fn sse_chunk(model: &Value, delta: Value, finish: Option<&str>) -> String {
    let v = json!({"id": "e2e", "object": "chat.completion.chunk", "created": 0, "model": model,
        "choices": [{"index": 0, "delta": delta, "finish_reason": finish}]});
    format!("data: {v}\n\n")
}

/// 假的 OpenAI 上游。回答"第 N 轮：<最后一条用户消息>"，N 是用户消息数，用来确认多轮历史完整传到了上游；
/// 用户消息是"慢"时每 200 毫秒输出一段，共 20 秒，用来测停止生成。
async fn fake_upstream(addr: &str) {
    let listener = tokio::net::TcpListener::bind(addr).await.expect("3399 端口被占用");
    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            tokio::spawn(async move {
                let Some(body) = read_request(&mut sock).await else { return };
                let users: Vec<String> = body["messages"]
                    .as_array()
                    .map(|a| a.iter().filter(|m| m["role"] == "user").filter_map(|m| m["content"].as_str().map(String::from)).collect())
                    .unwrap_or_default();
                let last = users.last().cloned().unwrap_or_default();
                let model = &body["model"];
                let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n";
                if sock.write_all(head.as_bytes()).await.is_err() {
                    return;
                }
                if last == "慢" {
                    for i in 0..100 {
                        let c = sse_chunk(model, json!({"content": format!("{i} ")}), None);
                        if sock.write_all(c.as_bytes()).await.is_err() {
                            return;
                        }
                        tokio::time::sleep(Duration::from_millis(200)).await;
                    }
                }
                let answer: Vec<char> = format!("第 {} 轮：{last}", users.len()).chars().collect();
                let (a, b) = answer.split_at(answer.len() / 2);
                let mut out = sse_chunk(model, json!({"role": "assistant", "reasoning_content": "想一想"}), None);
                out += &sse_chunk(model, json!({"content": a.iter().collect::<String>()}), None);
                out += &sse_chunk(model, json!({"content": b.iter().collect::<String>()}), None);
                out += &sse_chunk(model, json!({}), Some("stop"));
                out += "data: [DONE]\n\n";
                let _ = sock.write_all(out.as_bytes()).await;
            });
        }
    });
}

/// root 账号把测试用户的额度设成指定值
async fn set_user_quota(client: &Client, origin: &str, user_id: i64, quota: i64) {
    let pass = std::env::var("GOURDCHAT_E2E_ROOT_PASS").unwrap_or_else(|_| "E2e-Root-2026!".into());
    let login: Value = client
        .post(format!("{origin}/api/user/login"))
        .json(&json!({"username": "root", "password": pass}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let root = login["data"]["access_token"].as_str().expect("root 登录应成功").to_owned();
    let resp: Value = client
        .post(format!("{origin}/api/user/manage"))
        .header(AUTHORIZATION, format!("Bearer {root}"))
        .json(&json!({"id": user_id, "action": "add_quota", "mode": "override", "value": quota}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(resp["success"], true, "{resp}");
}

/// 正文、思考内容拼起来，最后一个事件单独返回
fn summarize(events: &[ChatEvent]) -> (String, String, ChatEvent) {
    let mut text = String::new();
    let mut reasoning = String::new();
    for e in events {
        match e {
            ChatEvent::Delta { text: t } => text += t,
            ChatEvent::Reasoning { text: t } => reasoning += t,
            _ => {}
        }
    }
    (text, reasoning, events.last().cloned().expect("至少有一个结束事件"))
}

fn msg(role: &str, content: &str) -> ChatMessage {
    ChatMessage { role: role.into(), content: content.into() }
}

async fn chat(client: &Client, state: &AuthState, device_id: &str, model: &str, messages: Vec<ChatMessage>, cancel: CancellationToken) -> Vec<ChatEvent> {
    let mut events = Vec::new();
    send_chat(client, state, device_id, model, None, &messages, &cancel, &mut |e| events.push(e)).await;
    events
}

#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn e2e_chat_stream_cancel_and_quota() {
    fake_upstream("127.0.0.1:3399").await;
    let origin = env("GOURDCHAT_E2E_SERVER");
    secrets::init_store().unwrap();
    let client = http::build_client();
    let state = AuthState::default();
    let user = desktop_login(&client, &state, &origin, Browser::Confirm).await.0.unwrap();
    secrets::delete_relay_key(&origin, user.id).unwrap();
    let device = uuid::Uuid::now_v7().to_string();
    let (c, s, d) = (&client, &state, device.as_str());

    // 多轮：第二轮带上第一轮的问答，上游看到 2 条用户消息
    let first = chat(c, s, d, "gpt-e2e", vec![msg("user", "你好")], CancellationToken::new()).await;
    let (text, reasoning, last) = summarize(&first);
    assert_eq!(text, "第 1 轮：你好", "{first:?}");
    assert_eq!(reasoning, "想一想");
    assert_eq!(last, ChatEvent::Done { finish_reason: Some("stop".into()) });
    assert!(first.iter().any(|e| matches!(e, ChatEvent::Usage { .. })), "new-api 应补上 usage：{first:?}");
    let history = vec![msg("system", "你是测试助手"), msg("user", "你好"), msg("assistant", &text), msg("user", "再见")];
    let second = chat(c, s, d, "gpt-e2e", history, CancellationToken::new()).await;
    assert_eq!(summarize(&second).0, "第 2 轮：再见", "{second:?}");
    let claude = chat(c, s, d, "claude-e2e", vec![msg("user", "hi")], CancellationToken::new()).await;
    assert_eq!(summarize(&claude).0, "第 1 轮：hi", "{claude:?}");

    // 停止生成：已收到的内容保留，以 Stopped 结束
    let cancel = CancellationToken::new();
    let trigger = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(1500)).await;
        trigger.cancel();
    });
    let started = std::time::Instant::now();
    let slow = chat(c, s, d, "gpt-e2e", vec![msg("user", "慢")], cancel).await;
    let (text, _, last) = summarize(&slow);
    assert_eq!(last, ChatEvent::Stopped, "{slow:?}");
    assert!(text.starts_with("0 1 "), "{text}");
    assert!(started.elapsed() < Duration::from_secs(5));

    // 余额不足：new-api 返回 403 insufficient_user_quota
    set_user_quota(c, &origin, user.id, 0).await;
    let broke = chat(c, s, d, "gpt-e2e", vec![msg("user", "你好")], CancellationToken::new()).await;
    set_user_quota(c, &origin, user.id, 50_000_000).await;
    match summarize(&broke).2 {
        ChatEvent::Error { kind, message } => assert_eq!(kind, ErrorKind::QuotaInsufficient, "{message}"),
        other => panic!("应为余额不足：{other:?}"),
    }

    // 不存在的模型：bad_request
    let missing = chat(c, s, d, "no-such-model-e2e", vec![msg("user", "你好")], CancellationToken::new()).await;
    assert!(matches!(summarize(&missing).2, ChatEvent::Error { kind: ErrorKind::BadRequest, .. }), "{missing:?}");

    // 清理：删掉本次的令牌，登出
    let key = token::prepare(c, s, d).await.unwrap();
    let web_token = web_login(c, &origin).await;
    client
        .delete(format!("{origin}/api/token/{}", key.token_id))
        .header(AUTHORIZATION, format!("Bearer {web_token}"))
        .send()
        .await
        .unwrap();
    secrets::delete_relay_key(&origin, user.id).unwrap();
    session::logout(c, s, &origin).await.unwrap();
}

/// M4：带本地存储的聊天。历史从数据库取，回答写回数据库
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn e2e_chat_persisted() {
    use crate::db::{Db, Owner, Part};
    use super::send_persisted;

    fake_upstream("127.0.0.1:3399").await;
    let origin = env("GOURDCHAT_E2E_SERVER");
    secrets::init_store().unwrap();
    let client = http::build_client();
    let state = AuthState::default();
    let user = desktop_login(&client, &state, &origin, Browser::Confirm).await.0.unwrap();
    secrets::delete_relay_key(&origin, user.id).unwrap();
    let device = uuid::Uuid::now_v7().to_string();
    let (c, s, d) = (&client, &state, device.as_str());
    let db = Db::open_in_memory().unwrap();
    let me = Owner { origin: origin.clone(), user_id: user.id };
    let conv = db.conv_create(me.clone(), None).await.unwrap();

    let send = |text: Option<&str>, cancel: CancellationToken| {
        let (db, me, id, text) = (db.clone(), me.clone(), conv.id.clone(), text.map(String::from));
        async move {
            let mut events = Vec::new();
            send_persisted(c, s, &db, d, me, id, "gpt-e2e", None, text, &cancel, &mut |e| events.push(e)).await.unwrap();
            events
        }
    };
    let text_of = |events: &[ChatEvent]| summarize(&events[1..]);

    let first = send(Some("你好"), CancellationToken::new()).await;
    assert!(matches!(&first[0], ChatEvent::Started { user_message_id: Some(_), title_changed: true, .. }), "{first:?}");
    assert_eq!(text_of(&first).0, "第 1 轮：你好");
    // 第二轮的历史来自数据库
    let second = send(Some("再见"), CancellationToken::new()).await;
    assert_eq!(text_of(&second).0, "第 2 轮：再见", "{second:?}");
    // 重新生成：删掉最后的回答，不带新消息
    let last_id = db.msg_list(me.clone(), conv.id.clone()).await.unwrap().last().unwrap().id.clone();
    db.msg_delete(me.clone(), last_id).await.unwrap();
    let regen = send(None, CancellationToken::new()).await;
    assert!(matches!(&regen[0], ChatEvent::Started { user_message_id: None, title_changed: false, .. }));
    assert_eq!(text_of(&regen).0, "第 2 轮：再见");

    // 停止生成：已收到的内容写进数据库，状态 stopped
    let cancel = CancellationToken::new();
    let trigger = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(2500)).await;
        trigger.cancel();
    });
    let slow = send(Some("慢"), cancel).await;
    let (partial, _, last) = text_of(&slow);
    assert_eq!(last, ChatEvent::Stopped);

    // 余额不足：错误写进数据库
    set_user_quota(c, &origin, user.id, 0).await;
    let broke = send(Some("你好"), CancellationToken::new()).await;
    set_user_quota(c, &origin, user.id, 50_000_000).await;
    assert!(matches!(broke.last(), Some(ChatEvent::Error { kind: ErrorKind::QuotaInsufficient, .. })), "{broke:?}");

    let msgs = db.msg_list(me.clone(), conv.id.clone()).await.unwrap();
    let summary: Vec<_> = msgs.iter().map(|m| (m.role.as_str(), m.status.as_str())).collect();
    assert_eq!(
        summary,
        [
            ("user", "complete"),
            ("assistant", "complete"),
            ("user", "complete"),
            ("assistant", "complete"),
            ("user", "complete"),
            ("assistant", "stopped"),
            ("user", "complete"),
            ("assistant", "error"),
        ]
    );
    assert_eq!(
        msgs[1].parts,
        vec![Part::Reasoning { text: "想一想".into() }, Part::Text { text: "第 1 轮：你好".into() }]
    );
    assert!(msgs[1].usage.is_some());
    assert_eq!(msgs[1].model_id.as_deref(), Some("gpt-e2e"));
    assert_eq!(msgs[5].parts, vec![Part::Text { text: partial.clone() }]);
    assert!(partial.starts_with("0 1 "), "{partial}");
    assert_eq!(msgs[7].error.as_ref().unwrap().kind, "quota_insufficient");
    assert_eq!(db.conv_list(me.clone(), None).await.unwrap()[0].title, "你好");

    let key = token::prepare(c, s, d).await.unwrap();
    let web_token = web_login(c, &origin).await;
    client
        .delete(format!("{origin}/api/token/{}", key.token_id))
        .header(AUTHORIZATION, format!("Bearer {web_token}"))
        .send()
        .await
        .unwrap();
    secrets::delete_relay_key(&origin, user.id).unwrap();
    session::logout(c, s, &origin).await.unwrap();
}
