use tauri::{AppHandle, Runtime};
use tauri_plugin_store::StoreExt;
use url::Url;

use crate::error::{AppError, AppResult};

const SETTINGS_FILE: &str = "settings.json";
const KEY_SERVER: &str = "server_origin";
const KEY_DEVICE_ID: &str = "device_id";

/// 编译期默认服务器地址，`GOURDCHAT_SERVER=https://example.com pnpm tauri build`
const DEFAULT_SERVER: Option<&str> = option_env!("GOURDCHAT_SERVER");

/// 把用户输入规范成源 `scheme://host[:port]`。
/// 只接受 https；http 只允许 localhost / 127.0.0.1（开发环境）。
pub fn normalize_origin(input: &str) -> AppResult<String> {
    let raw = input.trim();
    let invalid = || AppError::InvalidInput("服务器地址格式不正确，例如 https://api.example.com".into());
    let url = Url::parse(raw).map_err(|_| invalid())?;
    let host = url.host_str().ok_or_else(invalid)?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err(invalid());
    }
    match url.scheme() {
        "https" => {}
        "http" if host == "localhost" || host == "127.0.0.1" => {}
        "http" => return Err(AppError::InvalidInput("服务器地址必须使用 https://".into())),
        _ => return Err(invalid()),
    }
    Ok(url.origin().ascii_serialization())
}

pub fn get_server<R: Runtime>(app: &AppHandle<R>) -> Option<String> {
    let saved = app
        .store(SETTINGS_FILE)
        .ok()
        .and_then(|s| s.get(KEY_SERVER))
        .and_then(|v| v.as_str().map(str::to_owned))
        .filter(|s| !s.is_empty());
    saved.or_else(|| DEFAULT_SERVER.and_then(|d| normalize_origin(d).ok()))
}

pub fn require_server<R: Runtime>(app: &AppHandle<R>) -> AppResult<String> {
    get_server(app).ok_or_else(|| AppError::InvalidInput("请先设置服务器地址".into()))
}

/// 本机设备 ID（UUIDv7），首次调用时生成并保存（设计文档 5.1）
pub fn device_id<R: Runtime>(app: &AppHandle<R>) -> AppResult<String> {
    let store = app
        .store(SETTINGS_FILE)
        .map_err(|e| AppError::Internal(e.to_string()))?;
    if let Some(id) = store.get(KEY_DEVICE_ID).and_then(|v| v.as_str().map(str::to_owned)).filter(|s| s.len() >= 8) {
        return Ok(id);
    }
    let id = uuid::Uuid::now_v7().to_string();
    store.set(KEY_DEVICE_ID, id.clone());
    store.save().map_err(|e| AppError::Internal(e.to_string()))?;
    Ok(id)
}

pub fn set_server<R: Runtime>(app: &AppHandle<R>, input: &str) -> AppResult<String> {
    let origin = normalize_origin(input)?;
    let store = app
        .store(SETTINGS_FILE)
        .map_err(|e| AppError::Internal(e.to_string()))?;
    store.set(KEY_SERVER, origin.clone());
    store.save().map_err(|e| AppError::Internal(e.to_string()))?;
    Ok(origin)
}

#[cfg(test)]
mod tests {
    use super::normalize_origin;

    #[test]
    fn origin_rules() {
        assert_eq!(normalize_origin("https://a.com/x/y?z").unwrap(), "https://a.com");
        assert_eq!(normalize_origin(" https://a.com:8443/ ").unwrap(), "https://a.com:8443");
        assert_eq!(normalize_origin("http://localhost:3000").unwrap(), "http://localhost:3000");
        assert!(normalize_origin("http://a.com").is_err());
        assert!(normalize_origin("ftp://a.com").is_err());
        assert!(normalize_origin("a.com").is_err());
        assert!(normalize_origin("https://u:p@a.com").is_err());
    }
}
