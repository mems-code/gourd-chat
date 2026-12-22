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
