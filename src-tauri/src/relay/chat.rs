//! 聊天：POST /v1/chat/completions 流式请求、SSE 解析、取消（设计文档 7.1–7.3）

use std::time::Duration;

use eventsource_stream::Eventsource;
use futures_util::StreamExt;
use reqwest::header::{ACCEPT, AUTHORIZATION};
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio_util::sync::CancellationToken;

use super::token::is_group_forbidden;
use crate::error::AppError;

/// 一次回答的总时长上限。共享 Client 的 30 秒超时对流式回答太短，这里单独覆盖。
const TOTAL_TIMEOUT: Duration = Duration::from_secs(30 * 60);
/// 这么久没收到任何数据就判定连接中断。思考模型首个 token 可能要等一两分钟。
const IDLE_TIMEOUT: Duration = Duration::from_secs(180);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    TokenInvalid,
    QuotaInsufficient,
    GroupUnavailable,
    RateLimited,
    BadRequest,
    Upstream,
    Network,
    Unauthenticated,
    Internal,
}

/// 通过 Channel 推给前端的事件。每次请求以 Done、Stopped、Error 之一结束，且只有一个。
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ChatEvent {
    /// 消息已写入本地数据库，第一个事件（M4）
    Started { user_message_id: Option<String>, assistant_message_id: String, title_changed: bool },
    Reasoning { text: String },
    Delta { text: String },
    Usage { prompt: u64, completion: u64 },
    Done { finish_reason: Option<String> },
    /// 用户停止生成
    Stopped,
    Error { kind: ErrorKind, message: String },
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChatFailure {
    pub kind: ErrorKind,
    pub message: String,
}

impl ChatFailure {
    fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self { kind, message: message.into() }
    }
}

impl From<AppError> for ChatFailure {
    fn from(e: AppError) -> Self {
        let kind = match &e {
            AppError::Network(_) => ErrorKind::Network,
            AppError::Unauthenticated(_) => ErrorKind::Unauthenticated,
            AppError::TokenInvalid(_) => ErrorKind::TokenInvalid,
            AppError::GroupUnavailable(_) => ErrorKind::GroupUnavailable,
            AppError::Api(_) => ErrorKind::Upstream,
            _ => ErrorKind::Internal,
        };
        Self { kind, message: e.to_string() }
    }
}

#[derive(Deserialize)]
struct ErrorBody {
    error: ErrorDetail,
}

#[derive(Deserialize)]
struct ErrorDetail {
    #[serde(default)]
    message: String,
    /// new-api 里是字符串，有的上游是数字
    #[serde(default)]
    code: serde_json::Value,
}

/// HTTP 错误响应分类（设计文档 7.3）。new-api 的错误体是 OpenAI 格式。
pub fn classify(status: StatusCode, text: &str) -> ChatFailure {
    let (message, code) = match serde_json::from_str::<ErrorBody>(text) {
        Ok(b) => (b.error.message.trim().to_owned(), b.error.code.as_str().unwrap_or_default().to_owned()),
        Err(_) => (String::new(), String::new()),
    };
    let or_status = |fallback: &str| {
        if message.is_empty() { format!("{fallback}（HTTP {}）", status.as_u16()) } else { message.clone() }
    };
    match (status, code.as_str()) {
        (StatusCode::UNAUTHORIZED, _) => ChatFailure::new(ErrorKind::TokenInvalid, "本机令牌已失效"),
        (_, "insufficient_user_quota" | "pre_consume_token_quota_failed") => {
            ChatFailure::new(ErrorKind::QuotaInsufficient, or_status("余额不足"))
        }
        (StatusCode::FORBIDDEN, _) if is_group_forbidden(&message) => {
            ChatFailure::new(ErrorKind::GroupUnavailable, "服务器未开放桌面端分组，请联系管理员")
        }
        (StatusCode::TOO_MANY_REQUESTS, _) => ChatFailure::new(ErrorKind::RateLimited, "请求太频繁，请稍后再试"),
        // 模型不存在或当前分组下没有可用渠道（new-api 返回 404 或 503）
        (_, "model_not_found") => ChatFailure::new(ErrorKind::BadRequest, or_status("模型不可用")),
        (s, _) if s.is_client_error() => ChatFailure::new(ErrorKind::BadRequest, or_status("请求失败")),
        _ => ChatFailure::new(ErrorKind::Upstream, or_status("上游服务出错")),
    }
}

#[derive(Deserialize, Default)]
struct Chunk {
    #[serde(default)]
    choices: Vec<Choice>,
    usage: Option<Usage>,
    error: Option<ErrorDetail>,
}

#[derive(Deserialize)]
struct Choice {
    #[serde(default)]
    delta: Delta,
    finish_reason: Option<String>,
}

#[derive(Deserialize, Default)]
struct Delta {
    content: Option<String>,
    reasoning_content: Option<String>,
    reasoning: Option<String>,
}

#[derive(Deserialize)]
struct Usage {
    #[serde(default)]
    prompt_tokens: u64,
    #[serde(default)]
    completion_tokens: u64,
}

/// 前端可选的思考档位，原样作为 OpenAI 格式的 `reasoning_effort` 发给 new-api
pub const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

/// 发送一次流式请求，把增量通过 `emit` 推出去。`effort` 为 None 时请求里没有 `reasoning_effort`。
/// 返回 Ok 时已经发出了 Done 或 Stopped；返回 Err 时没有发出结束事件，由调用方决定重试还是上报。
#[allow(clippy::too_many_arguments)]
pub async fn stream(
    client: &Client,
    origin: &str,
    key: &str,
    model: &str,
    effort: Option<&str>,
    messages: &[ChatMessage],
    cancel: &CancellationToken,
    emit: &mut (dyn FnMut(ChatEvent) + Send),
) -> Result<(), ChatFailure> {
    let mut body = json!({
        "model": model,
        "stream": true,
        "stream_options": {"include_usage": true},
        "messages": messages,
    });
    if let Some(effort) = effort {
        body["reasoning_effort"] = effort.into();
    }
    let req = client
        .post(format!("{origin}/v1/chat/completions"))
        .header(AUTHORIZATION, format!("Bearer {key}"))
        .header(ACCEPT, "text/event-stream")
        .timeout(TOTAL_TIMEOUT)
        .json(&body);
    let resp = tokio::select! {
        _ = cancel.cancelled() => { emit(ChatEvent::Stopped); return Ok(()); }
        r = tokio::time::timeout(IDLE_TIMEOUT, req.send()) => match r {
            Err(_) => return Err(ChatFailure::new(ErrorKind::Network, "等待服务器响应超时")),
            Ok(r) => r.map_err(AppError::from)?,
        },
    };
    let status = resp.status();
    if !status.is_success() {
        let text = resp.text().await.unwrap_or_default();
        return Err(classify(status, &text));
    }

    let mut events = resp.bytes_stream().eventsource();
    let mut finish_reason: Option<String> = None;
    loop {
        let next = tokio::select! {
            _ = cancel.cancelled() => { emit(ChatEvent::Stopped); return Ok(()); }
            n = tokio::time::timeout(IDLE_TIMEOUT, events.next()) => n,
        };
        let event = match next {
            Err(_) => return Err(ChatFailure::new(ErrorKind::Network, "长时间没有收到数据，连接已中断")),
            Ok(None) if finish_reason.is_some() => break,
            Ok(None) => return Err(ChatFailure::new(ErrorKind::Network, "连接意外中断")),
            Ok(Some(Err(_))) => return Err(ChatFailure::new(ErrorKind::Network, "连接意外中断")),
            Ok(Some(Ok(e))) => e,
        };
        let data = event.data.trim();
        if data == "[DONE]" {
            break;
        }
        // 无法解析的块（心跳、注释等）直接跳过
        let Ok(chunk) = serde_json::from_str::<Chunk>(data) else { continue };
        if let Some(err) = chunk.error {
            let message = if err.message.trim().is_empty() { "上游服务出错".to_owned() } else { err.message };
            return Err(ChatFailure::new(ErrorKind::Upstream, message));
        }
        for choice in chunk.choices {
            let reasoning = choice.delta.reasoning_content.or(choice.delta.reasoning);
            if let Some(text) = reasoning.filter(|t| !t.is_empty()) {
                emit(ChatEvent::Reasoning { text });
            }
            if let Some(text) = choice.delta.content.filter(|t| !t.is_empty()) {
                emit(ChatEvent::Delta { text });
            }
            if choice.finish_reason.is_some() {
                finish_reason = choice.finish_reason;
            }
        }
        if let Some(u) = chunk.usage {
            emit(ChatEvent::Usage { prompt: u.prompt_tokens, completion: u.completion_tokens });
        }
    }
    emit(ChatEvent::Done { finish_reason });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use tokio::sync::oneshot;

    /// 本机假服务器：按 Content-Length 读完请求，把 JSON 请求体交给测试，再按片段写回响应，
    /// 每段之间停 `gap`，写完后保持连接 `hold`
    async fn mock(parts: Vec<String>, gap: Duration, hold: Duration) -> (String, oneshot::Receiver<serde_json::Value>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = oneshot::channel();
        tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 64 * 1024];
            let mut got = Vec::new();
            let head_end = loop {
                if let Some(p) = got.windows(4).position(|w| w == b"\r\n\r\n") {
                    break p + 4;
                }
                let n = sock.read(&mut buf).await.unwrap();
                if n == 0 {
                    return;
                }
                got.extend_from_slice(&buf[..n]);
            };
            let head = String::from_utf8_lossy(&got[..head_end]).to_ascii_lowercase();
            let len: usize = head
                .lines()
                .find_map(|l| l.strip_prefix("content-length:"))
                .and_then(|v| v.trim().parse().ok())
                .unwrap_or(0);
            while got.len() < head_end + len {
                let n = sock.read(&mut buf).await.unwrap();
                if n == 0 {
                    return;
                }
                got.extend_from_slice(&buf[..n]);
            }
            let _ = tx.send(serde_json::from_slice(&got[head_end..head_end + len]).unwrap_or_default());
            for p in parts {
                if sock.write_all(p.as_bytes()).await.is_err() {
                    return;
                }
                let _ = sock.flush().await;
                tokio::time::sleep(gap).await;
            }
            tokio::time::sleep(hold).await;
        });
        (format!("http://{addr}"), rx)
    }

    fn sse_head() -> String {
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n".into()
    }

    fn data(v: serde_json::Value) -> String {
        format!("data: {v}\n\n")
    }

    async fn run(origin: &str, effort: Option<&str>, cancel: &CancellationToken) -> (Vec<ChatEvent>, Result<(), ChatFailure>) {
        let client = crate::http::build_client();
        let mut events = Vec::new();
        let msgs = [ChatMessage { role: "user".into(), content: "hi".into() }];
        let r = stream(&client, origin, "sk-test", "gpt-x", effort, &msgs, cancel, &mut |e| events.push(e)).await;
        (events, r)
    }

    #[tokio::test]
    async fn reasoning_effort_only_when_chosen() {
        for (effort, want) in [(Some("max"), Some(json!("max"))), (None, None)] {
            let parts = vec![sse_head(), data(json!({"choices":[{"delta":{},"finish_reason":"stop"}]})), "data: [DONE]\n\n".into()];
            let (origin, body) = mock(parts, Duration::ZERO, Duration::ZERO).await;
            run(&origin, effort, &CancellationToken::new()).await.1.unwrap();
            let body = body.await.unwrap();
            // 先确认读到的是完整请求体，否则"没有这个键"会白白成立
            assert_eq!(body["model"], "gpt-x", "{body}");
            assert_eq!(body.get("reasoning_effort").cloned(), want, "{body}");
        }
    }

    #[tokio::test]
    async fn parses_reasoning_content_usage_and_done() {
        let parts = vec![
            sse_head(),
            data(json!({"choices":[{"delta":{"role":"assistant","reasoning_content":"想"}}]})),
            data(json!({"choices":[{"delta":{"reasoning":"一下"}}]})),
            ": keep-alive\n\n".into(),
            data(json!({"choices":[{"delta":{"content":"你"}}]})),
            data(json!({"choices":[{"delta":{"content":"好"},"finish_reason":"stop"}]})),
            data(json!({"choices":[],"usage":{"prompt_tokens":3,"completion_tokens":5}})),
            "data: [DONE]\n\n".into(),
        ];
        let (origin, _) = mock(parts, Duration::from_millis(5), Duration::ZERO).await;
        let (events, r) = run(&origin, None, &CancellationToken::new()).await;
        r.unwrap();
        assert_eq!(
            events,
            vec![
                ChatEvent::Reasoning { text: "想".into() },
                ChatEvent::Reasoning { text: "一下".into() },
                ChatEvent::Delta { text: "你".into() },
                ChatEvent::Delta { text: "好".into() },
                ChatEvent::Usage { prompt: 3, completion: 5 },
                ChatEvent::Done { finish_reason: Some("stop".into()) },
            ]
        );
    }

    #[tokio::test]
    async fn cancel_keeps_received_text() {
        let parts = vec![sse_head(), data(json!({"choices":[{"delta":{"content":"部分"}}]}))];
        let (origin, _) = mock(parts, Duration::ZERO, Duration::from_secs(30)).await;
        let cancel = CancellationToken::new();
        let c2 = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(300)).await;
            c2.cancel();
        });
        let (events, r) = tokio::time::timeout(Duration::from_secs(5), run(&origin, None, &cancel)).await.unwrap();
        r.unwrap();
        assert_eq!(events, vec![ChatEvent::Delta { text: "部分".into() }, ChatEvent::Stopped]);
    }

    #[tokio::test]
    async fn eof_without_finish_is_network_error() {
        let parts = vec![sse_head(), data(json!({"choices":[{"delta":{"content":"半"}}]}))];
        let (origin, _) = mock(parts, Duration::ZERO, Duration::ZERO).await;
        let (events, r) = run(&origin, None, &CancellationToken::new()).await;
        assert_eq!(events, vec![ChatEvent::Delta { text: "半".into() }]);
        assert_eq!(r.unwrap_err().kind, ErrorKind::Network);
    }

    #[tokio::test]
    async fn error_inside_stream_is_upstream() {
        let parts = vec![sse_head(), data(json!({"error":{"message":"upstream overloaded","type":"x"}}))];
        let (origin, _) = mock(parts, Duration::ZERO, Duration::ZERO).await;
        let (_, r) = run(&origin, None, &CancellationToken::new()).await;
        assert_eq!(r.unwrap_err(), ChatFailure::new(ErrorKind::Upstream, "upstream overloaded"));
    }

    #[tokio::test]
    async fn http_error_is_classified() {
        let body = r#"{"error":{"message":"用户额度不足, 剩余额度: $0.00","type":"new_api_error","code":"insufficient_user_quota"}}"#;
        let resp = format!(
            "HTTP/1.1 403 Forbidden\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let (origin, _) = mock(vec![resp], Duration::ZERO, Duration::ZERO).await;
        let (events, r) = run(&origin, None, &CancellationToken::new()).await;
        assert!(events.is_empty());
        let f = r.unwrap_err();
        assert_eq!(f.kind, ErrorKind::QuotaInsufficient);
        assert!(f.message.contains("额度不足"));
    }

    #[test]
    fn classify_table() {
        let k = |s: u16, t: &str| classify(StatusCode::from_u16(s).unwrap(), t).kind;
        assert_eq!(k(401, ""), ErrorKind::TokenInvalid);
        // 令牌跟随用户分组（默认构建）时，带分组名的 403 不再归为桌面端分组未开放
        assert_eq!(k(403, r#"{"error":{"message":"无权访问 gourdchat 分组","code":""}}"#), ErrorKind::BadRequest);
        assert_eq!(k(403, r#"{"error":{"message":"x","code":"pre_consume_token_quota_failed"}}"#), ErrorKind::QuotaInsufficient);
        assert_eq!(k(429, ""), ErrorKind::RateLimited);
        assert_eq!(k(503, r#"{"error":{"message":"no channel","code":"model_not_found"}}"#), ErrorKind::BadRequest);
        assert_eq!(k(400, r#"{"error":{"message":"bad","code":400}}"#), ErrorKind::BadRequest);
        assert_eq!(k(502, "<html>"), ErrorKind::Upstream);
        assert_eq!(classify(StatusCode::BAD_GATEWAY, "").message, "上游服务出错（HTTP 502）");
    }
}
