//! 模型列表：GET /v1/models（设计文档 6.1）

use reqwest::header::AUTHORIZATION;
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};

use super::token::TOKEN_GROUP;
use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ModelInfo {
    pub id: String,
    #[serde(default)]
    pub owned_by: String,
}

#[derive(Deserialize)]
struct ModelList {
    #[serde(default)]
    data: Vec<ModelInfo>,
}

#[derive(Deserialize)]
struct OpenAiErrorBody {
    error: OpenAiError,
}

#[derive(Deserialize)]
struct OpenAiError {
    #[serde(default)]
    message: String,
}

/// 把 /v1/* 的错误响应转成 AppError。new-api 的错误体是 OpenAI 格式。
pub fn relay_error(status: StatusCode, text: &str) -> AppError {
    let message = serde_json::from_str::<OpenAiErrorBody>(text)
        .map(|b| b.error.message)
        .unwrap_or_default();
    match status {
        StatusCode::UNAUTHORIZED => AppError::TokenInvalid("本机令牌已失效".into()),
        // 分组无权访问或已弃用：这两条消息没有错误码，会按语言翻译，但一定带分组名
        StatusCode::FORBIDDEN if message.contains(TOKEN_GROUP) => {
            AppError::GroupUnavailable("服务器未开放桌面端分组，请联系管理员".into())
        }
        StatusCode::TOO_MANY_REQUESTS => AppError::Api("请求太频繁，请稍后再试".into()),
        _ if message.trim().is_empty() => AppError::Api(format!("请求失败（HTTP {}）", status.as_u16())),
        _ => AppError::Api(message),
    }
}

pub async fn fetch(client: &Client, origin: &str, key: &str) -> AppResult<Vec<ModelInfo>> {
    let resp = client
        .get(format!("{origin}/v1/models"))
        .header(AUTHORIZATION, format!("Bearer {key}"))
        .send()
        .await?;
    let status = resp.status();
    let text = resp.text().await?;
    if !status.is_success() {
        return Err(relay_error(status, &text));
    }
    let list: ModelList =
        serde_json::from_str(&text).map_err(|_| AppError::Internal("模型列表格式不正确".into()))?;
    let mut models = list.data;
    models.sort_by(|a, b| a.id.cmp(&b.id));
    models.dedup_by(|a, b| a.id == b.id);
    Ok(models)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_errors() {
        let forbidden = r#"{"error":{"message":"无权访问 gourdchat 分组 (request id: x)","type":"new_api_error","code":""}}"#;
        assert!(matches!(relay_error(StatusCode::FORBIDDEN, forbidden), AppError::GroupUnavailable(_)));
        let quota = r#"{"error":{"message":"用户额度不足","type":"new_api_error"}}"#;
        assert!(matches!(relay_error(StatusCode::FORBIDDEN, quota), AppError::Api(m) if m == "用户额度不足"));
        assert!(matches!(relay_error(StatusCode::UNAUTHORIZED, ""), AppError::TokenInvalid(_)));
        assert!(matches!(relay_error(StatusCode::BAD_GATEWAY, "oops"), AppError::Api(m) if m.contains("502")));
    }
}
