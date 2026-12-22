use std::time::Duration;

use reqwest::{Client, RequestBuilder, Response, StatusCode};
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::error::{AppError, AppResult};

/// 所有请求共用一个 Client。不开 cookie store：刷新令牌由我们自己从 Set-Cookie 里取。
pub fn build_client() -> Client {
    Client::builder()
        .user_agent(concat!("GourdChat/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .expect("reqwest client")
}

/// new-api `/api/*` 的统一响应体
#[derive(Debug, Deserialize)]
pub struct ApiEnvelope<T> {
    #[serde(default)]
    pub success: bool,
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub message_key: Option<String>,
    #[serde(default)]
    pub code: Option<String>,
    pub data: Option<T>,
}

/// 解析出的响应：HTTP 状态 + 响应体 + 原始响应头
pub struct ApiResponse<T> {
    pub status: StatusCode,
    pub body: ApiEnvelope<T>,
    pub headers: reqwest::header::HeaderMap,
}

pub async fn send<T: DeserializeOwned>(req: RequestBuilder) -> AppResult<ApiResponse<T>> {
    let resp: Response = req.send().await?;
    let status = resp.status();
    let headers = resp.headers().clone();
    let text = resp.text().await?;
    if status == StatusCode::TOO_MANY_REQUESTS {
        return Err(AppError::Api("请求太频繁，请稍后再试".into()));
    }
    let body = serde_json::from_str::<ApiEnvelope<T>>(&text).map_err(|_| {
        if status.is_success() {
            AppError::Internal("服务器响应格式不正确".into())
        } else {
            AppError::Network(format!("服务器返回 HTTP {}", status.as_u16()))
        }
    })?;
    Ok(ApiResponse { status, body, headers })
}

impl<T: DeserializeOwned> ApiResponse<T> {
    /// success=true 时取 data，否则把服务端 message 原样作为错误
    pub fn into_data(self) -> AppResult<T> {
        if self.status == StatusCode::UNAUTHORIZED {
            return Err(AppError::unauthenticated());
        }
        if !self.body.success {
            return Err(AppError::Api(self.body.error_message(self.status)));
        }
        // data 为 null 时，允许 () / Option / Value 这类能从 null 反序列化的类型
        match self.body.data {
            Some(d) => Ok(d),
            None => serde_json::from_value(serde_json::Value::Null)
                .map_err(|_| AppError::Internal("服务器响应缺少 data".into())),
        }
    }
}

impl<T> ApiEnvelope<T> {
    /// 给用户看的错误消息：认证流程常见的 key 翻成中文，其余原样显示
    pub fn error_message(&self, status: StatusCode) -> String {
        if let Some(zh) = self.message_key.as_deref().and_then(translate) {
            return zh.to_owned();
        }
        if self.message.trim().is_empty() {
            format!("请求失败（HTTP {}）", status.as_u16())
        } else {
            self.message.clone()
        }
    }
}

/// new-api 返回英文 message 和 message_key，由客户端自行翻译
fn translate(key: &str) -> Option<&'static str> {
    Some(match key {
        "Username or password is incorrect, or user has been banned" => "用户名或密码错误，或账号已被封禁",
        "Invalid parameters" => "请求参数无效",
        "User has been banned" => "账号已被封禁",
        "Password login has been disabled by administrator" => "当前服务器未开放密码登录",
        "Database error, please contact the administrator" => "服务器数据库出错，请联系管理员",
        "Verification failed. Please try again." => "验证码错误，请重试",
        "Two-factor authentication is temporarily locked." => "两步验证已被临时锁定，请稍后再试",
        "This verification method is currently unavailable." => "该验证方式暂不可用",
        "Turnstile token is empty" => "缺少人机验证结果，请重新登录",
        "Turnstile verification failed, please refresh and try again!" => "人机验证失败，请重新登录",
        _ => return None,
    })
}
