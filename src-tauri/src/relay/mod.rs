pub mod chat;
pub mod models;
pub mod token;

#[cfg(test)]
mod e2e_tests;

use reqwest::Client;

use crate::auth::{AuthState, session};
use crate::db::Db;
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
pub async fn send_chat(
    client: &Client,
    auth: &AuthState,
    device_id: &str,
    model: &str,
    messages: &[ChatMessage],
    cancel: &CancellationToken,
    emit: &mut (dyn FnMut(ChatEvent) + Send),
) {
    let result: Result<(), ChatFailure> = async {
        let (origin, _) = session::current(auth).await?;
        let mut retried = false;
        loop {
            let key = token::prepare(client, auth, device_id).await?;
            match chat::stream(client, &origin, &key.key, model, messages, cancel, emit).await {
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
