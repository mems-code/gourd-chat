use serde::Serialize;

/// 返回给前端的错误，序列化成 `{kind, message}`。
#[derive(Debug, thiserror::Error, Serialize)]
#[serde(tag = "kind", content = "message", rename_all = "snake_case")]
pub enum AppError {
    /// 连不上服务器、超时
    #[error("{0}")]
    Network(String),
    /// 服务端返回 success=false，message 原样展示
    #[error("{0}")]
    Api(String),
    /// 登录会话失效，需要回到登录页
    #[error("{0}")]
    Unauthenticated(String),
    #[error("{0}")]
    InvalidInput(String),
    /// 用户在网页上点了取消，或在客户端取消了等待
    #[error("{0}")]
    LoginCancelled(String),
    #[error("{0}")]
    LoginTimeout(String),
    /// 服务器没有打桌面端授权补丁
    #[error("{0}")]
    Unsupported(String),
    #[error("{0}")]
    Keyring(String),
    /// 中转接口拒绝了设备令牌（被删除或禁用），调用方应重新准备令牌
    #[error("{0}")]
    TokenInvalid(String),
    /// 服务器没有开放设备令牌的分组（设计文档 2.2、7.3）
    #[error("{0}")]
    GroupUnavailable(String),
    #[error("{0}")]
    Internal(String),
}

pub type AppResult<T> = Result<T, AppError>;

impl AppError {
    pub fn unauthenticated() -> Self {
        AppError::Unauthenticated("登录已失效，请重新登录".into())
    }
}

impl From<reqwest::Error> for AppError {
    fn from(e: reqwest::Error) -> Self {
        if e.is_decode() {
            AppError::Internal("服务器响应格式不正确".into())
        } else if e.is_timeout() {
            AppError::Network("连接服务器超时".into())
        } else {
            AppError::Network("无法连接服务器".into())
        }
    }
}

impl From<keyring_core::Error> for AppError {
    fn from(e: keyring_core::Error) -> Self {
        AppError::Keyring(format!("系统钥匙串访问失败：{e}"))
    }
}

impl From<tauri::Error> for AppError {
    fn from(e: tauri::Error) -> Self {
        AppError::Internal(e.to_string())
    }
}
