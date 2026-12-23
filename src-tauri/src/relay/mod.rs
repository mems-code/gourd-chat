pub mod models;
pub mod token;

use reqwest::Client;

use crate::auth::{AuthState, session};
use crate::db::Db;
use crate::error::{AppError, AppResult};
use models::ModelInfo;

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
