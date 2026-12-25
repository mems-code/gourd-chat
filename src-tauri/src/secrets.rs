//! 系统钥匙串读写。条目 service 固定为 `gourdchat`，user 字段按设计文档 4.2、5.1 命名。

use keyring_core::{Entry, Error as KeyringError};
use serde::{Deserialize, Serialize};

use crate::error::AppResult;

const SERVICE: &str = "gourdchat";

/// 启动时调用一次，选定平台的凭据存储
pub fn init_store() -> AppResult<()> {
    #[cfg(target_os = "windows")]
    keyring_core::set_default_store(windows_native_keyring_store::Store::new()?);
    #[cfg(target_os = "macos")]
    keyring_core::set_default_store(apple_native_keyring_store::keychain::Store::new()?);
    Ok(())
}

/// 刷新令牌及其会话 ID
#[derive(Serialize, Deserialize, Clone)]
pub struct StoredSession {
    pub refresh_token: String,
    pub sid: String,
    pub user_id: i64,
}

fn refresh_entry(origin: &str) -> AppResult<Entry> {
    Ok(Entry::new(SERVICE, &format!("gourdchat/{origin}/refresh"))?)
}

pub fn load_session(origin: &str) -> AppResult<Option<StoredSession>> {
    match refresh_entry(origin)?.get_password() {
        // 内容损坏视同没有
        Ok(s) => Ok(serde_json::from_str(&s).ok()),
        Err(KeyringError::NoEntry) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

pub fn save_session(origin: &str, session: &StoredSession) -> AppResult<()> {
    let json = serde_json::to_string(session).expect("serialize session");
    refresh_entry(origin)?.set_password(&json)?;
    Ok(())
}

pub fn delete_session(origin: &str) -> AppResult<()> {
    match refresh_entry(origin)?.delete_credential() {
        Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
        Err(e) => Err(e.into()),
    }
}

/// 设备专用 sk- 令牌（设计文档 5.1）
#[derive(Serialize, Deserialize, Clone)]
pub struct StoredRelayKey {
    pub token_id: i64,
    pub name: String,
    pub key: String,
    /// 存 Key 时令牌的分组；旧版本存的没有这个字段
    #[serde(default)]
    pub group: Option<String>,
}

fn relay_entry(origin: &str, user_id: i64) -> AppResult<Entry> {
    Ok(Entry::new(SERVICE, &format!("gourdchat/{origin}/sk/{user_id}"))?)
}

pub fn load_relay_key(origin: &str, user_id: i64) -> AppResult<Option<StoredRelayKey>> {
    match relay_entry(origin, user_id)?.get_password() {
        Ok(s) => Ok(serde_json::from_str(&s).ok()),
        Err(KeyringError::NoEntry) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

pub fn save_relay_key(origin: &str, user_id: i64, key: &StoredRelayKey) -> AppResult<()> {
    let json = serde_json::to_string(key).expect("serialize relay key");
    relay_entry(origin, user_id)?.set_password(&json)?;
    Ok(())
}

pub fn delete_relay_key(origin: &str, user_id: i64) -> AppResult<()> {
    match relay_entry(origin, user_id)?.delete_credential() {
        Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
        Err(e) => Err(e.into()),
    }
}
