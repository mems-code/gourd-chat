pub mod chat;
pub mod models;
pub mod token;

#[cfg(test)]
mod e2e_tests;

use reqwest::Client;

use crate::auth::{AuthState, session};
use std::time::{Duration, Instant};

use crate::db::{Db, MsgError, Owner, Usage, parts_from};
use crate::error::{AppError, AppResult};
use chat::{ChatEvent, ChatFailure, ChatMessage, ErrorKind};
use models::ModelInfo;
use tokio_util::sync::CancellationToken;

/// 拉取模型列表并写缓存。设备令牌被拒绝（401）时重新准备一次令牌再试（设计文档 5.2）。
pub async fn refresh_models(client: &Client, auth: &AuthState, db: &Db, device_id: &str) -> AppResult<Vec<ModelInfo>> {
    let (origin, user_id) = session::current(auth).await?;
    let mut retried = false;
    let models = loop {
        let key = token::prepare(client, auth, device_id).await?;
        match models::fetch(client, &origin, &key.key).await {
            Err(AppError::TokenInvalid(_)) if !retried => {
                retried = true;
                token::invalidate(auth).await?;
            }
            Err(AppError::TokenInvalid(_)) => {
                return Err(AppError::TokenInvalid("本机令牌无法使用，请在网页的令牌管理中检查后重试".into()));
            }
            other => break other?,
        }
    };
    db.replace_models(&origin, user_id, &models).await?;
    Ok(models)
}

/// 发送一次聊天。所有结果都通过 `emit` 推出，最后一定有一个 Done、Stopped 或 Error。
/// 设备令牌被拒绝（401）时重新准备一次令牌再试；401 只会出现在流开始之前，不会重复输出内容。
#[allow(clippy::too_many_arguments)]
pub async fn send_chat(
    client: &Client,
    auth: &AuthState,
    device_id: &str,
    model: &str,
    effort: Option<&str>,
    messages: &[ChatMessage],
    cancel: &CancellationToken,
    emit: &mut (dyn FnMut(ChatEvent) + Send),
) {
    let result: Result<(), ChatFailure> = async {
        let (origin, _) = session::current(auth).await?;
        let mut retried = false;
        loop {
            let key = token::prepare(client, auth, device_id).await?;
            match chat::stream(client, &origin, &key.key, model, effort, messages, cancel, emit).await {
                Err(f) if f.kind == ErrorKind::TokenInvalid && !retried => {
                    retried = true;
                    token::invalidate(auth).await?;
                }
                Err(f) if f.kind == ErrorKind::TokenInvalid => {
                    return Err(ChatFailure {
                        kind: f.kind,
                        message: "本机令牌无法使用，请在网页的令牌管理中检查后重试".into(),
                    });
                }
                other => return other,
            }
        }
    }
    .await;
    if let Err(f) = result {
        emit(ChatEvent::Error { kind: f.kind, message: f.message });
    }
}

/// 生成过程中每隔这么久把已收到的内容写一次库
const PROGRESS_SAVE_EVERY: Duration = Duration::from_secs(2);

/// 带本地存储的聊天（设计文档 8）：写入用户消息和 streaming 状态的助手消息，从库里取历史，
/// 流式过程中定期保存，结束后写入最终状态。第一个事件是 Started；结束事件在最终内容写库之后才发出。
/// 会话不存在、正在生成等开始前的错误直接返回 Err，此时什么也没写。
#[allow(clippy::too_many_arguments)]
pub async fn send_persisted(
    client: &Client,
    auth: &AuthState,
    db: &Db,
    device_id: &str,
    owner: Owner,
    conversation_id: String,
    model: &str,
    effort: Option<&str>,
    text: Option<String>,
    cancel: &CancellationToken,
    out: &mut (dyn FnMut(ChatEvent) + Send),
) -> AppResult<()> {
    let begin = db.chat_begin(owner, conversation_id, text, model.to_owned()).await?;
    let assistant_id = begin.assistant_message_id.clone();
    out(ChatEvent::Started {
        user_message_id: begin.user_message_id.clone(),
        assistant_message_id: assistant_id.clone(),
        title_changed: begin.title_changed,
    });

    let mut text = String::new();
    let mut reasoning = String::new();
    let mut usage: Option<Usage> = None;
    let mut terminal: Option<ChatEvent> = None;
    let mut last_save = Instant::now();
    {
        let mut emit = |e: ChatEvent| {
            match &e {
                ChatEvent::Reasoning { text: t } => reasoning.push_str(t),
                ChatEvent::Delta { text: t } => text.push_str(t),
                ChatEvent::Usage { prompt, completion } => usage = Some(Usage { prompt: *prompt, completion: *completion }),
                ChatEvent::Done { .. } | ChatEvent::Stopped | ChatEvent::Error { .. } => {
                    terminal = Some(e);
                    return;
                }
                ChatEvent::Started { .. } => {}
            }
            out(e);
            if last_save.elapsed() >= PROGRESS_SAVE_EVERY {
                last_save = Instant::now();
                let (db, id, parts) = (db.clone(), assistant_id.clone(), parts_from(&reasoning, &text));
                tauri::async_runtime::spawn(async move {
                    let _ = db.msg_progress(id, parts).await;
                });
            }
        };
        send_chat(client, auth, device_id, model, effort, &begin.history, cancel, &mut emit).await;
    }
    let terminal = terminal.unwrap_or(ChatEvent::Error { kind: ErrorKind::Network, message: "连接意外中断".into() });
    let (status, error) = match &terminal {
        ChatEvent::Done { .. } => ("complete", None),
        ChatEvent::Stopped => ("stopped", None),
        ChatEvent::Error { kind, message } => {
            let kind = serde_json::to_value(kind).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default();
            ("error", Some(MsgError { kind, message: message.clone() }))
        }
        _ => ("error", None),
    };
    if let Err(e) = db.msg_finish(assistant_id, parts_from(&reasoning, &text), status, error, usage).await {
        eprintln!("保存回答失败：{e}");
    }
    out(terminal);
    Ok(())
}
