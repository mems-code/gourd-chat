pub mod cookie;
pub mod crypto;
pub mod login;
pub mod session;
pub mod turnstile;

#[cfg(test)]
mod e2e_tests;

use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

/// 返回前端的用户信息（只挑客户端用得到的字段）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct User {
    pub id: i64,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub role: i64,
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub quota: i64,
    #[serde(default)]
    pub used_quota: i64,
}

#[derive(Debug, Deserialize)]
pub struct SessionView {
    pub sid: String,
}

/// 登录、两步验证、刷新成功时的 data
#[derive(Debug, Deserialize)]
pub struct AuthData {
    pub access_token: String,
    pub access_expires_at: i64,
    pub session: SessionView,
    pub user: User,
}

/// 内存中的登录态。访问令牌只在这里，不落盘。
pub struct Session {
    pub origin: String,
    pub access_token: String,
    /// Unix 秒
    pub access_expires_at: i64,
    pub sid: String,
    pub refresh_token: String,
    pub user_id: i64,
}

#[derive(Default)]
pub struct AuthState {
    pub session: Mutex<Option<Session>>,
    /// 刷新单飞锁：new-api 检测到同一刷新令牌被重复使用会判定为盗用
    pub refresh_lock: Mutex<()>,
}

pub fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
