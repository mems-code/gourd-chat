//! 所有 #[tauri::command]。返回值里永远不包含访问令牌、刷新令牌和 sk- Key。

use reqwest::Method;
use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tokio::sync::oneshot;
use tauri_plugin_opener::OpenerExt;

use crate::auth::login::{self, ServerStatus};
use crate::auth::{AuthState, User, session};
use crate::config;
use crate::db::Db;
use crate::error::{AppError, AppResult};
use crate::relay::{self, models::ModelInfo};

pub struct AppState {
    pub client: reqwest::Client,
    pub auth: AuthState,
    pub db: Db,
    pub pending_login: std::sync::Mutex<Option<PendingLogin>>,
}

#[tauri::command]
pub fn server_get(app: AppHandle) -> Option<String> {
    config::get_server(&app)
}

/// 修改服务器地址。会清掉当前内存中的登录态（钥匙串按服务器分开存，不受影响）
#[tauri::command]
pub async fn server_set(app: AppHandle, state: State<'_, AppState>, url: String) -> AppResult<String> {
    let origin = config::set_server(&app, &url)?;
    let mut guard = state.auth.session.lock().await;
    if guard.as_ref().is_some_and(|s| s.origin != origin) {
        *guard = None;
    }
    Ok(origin)
}

#[derive(Serialize)]
pub struct StatusResult {
    origin: String,
    status: ServerStatus,
}

#[tauri::command]
pub async fn server_status(app: AppHandle, state: State<'_, AppState>) -> AppResult<StatusResult> {
    let origin = config::require_server(&app)?;
    let status = login::fetch_status(&state.client, &origin).await?;
    Ok(StatusResult { origin, status })
}

/// 正在进行的浏览器登录：取消用的发送端和授权页地址（"重新打开浏览器"用）
pub struct PendingLogin {
    cancel: oneshot::Sender<()>,
    url: String,
}

/// 在浏览器中登录。一直等到用户在网页上确认、取消或超时才返回。
#[tauri::command]
pub async fn auth_browser_login(app: AppHandle, state: State<'_, AppState>) -> AppResult<User> {
    let origin = config::require_server(&app)?;
    let (cancel_tx, cancel_rx) = oneshot::channel();
    let mut own_url = String::new();
    let open = |url: &str| {
        // 新的登录会替换旧的：旧的发送端被丢弃，旧的等待随之结束
        own_url = url.to_owned();
        *state.pending_login.lock().unwrap() = Some(PendingLogin { cancel: cancel_tx, url: url.to_owned() });
        app.opener()
            .open_url(url, None::<&str>)
            .map_err(|e| AppError::Internal(format!("无法打开浏览器：{e}")))
    };
    let result = login::browser_login(
        &state.client,
        &state.auth,
        &origin,
        &login::device_name(),
        login::LOGIN_TIMEOUT,
        open,
        cancel_rx,
    )
    .await;
    {
        let mut pending = state.pending_login.lock().unwrap();
        if pending.as_ref().is_some_and(|p| p.url == own_url) {
            *pending = None;
        }
    }
    if result.is_ok()
        && let Some(window) = app.get_webview_window("main")
    {
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
    result
}

/// 取消正在等待的浏览器登录
#[tauri::command]
pub fn auth_browser_cancel(state: State<'_, AppState>) {
    if let Some(pending) = state.pending_login.lock().unwrap().take() {
        let _ = pending.cancel.send(());
    }
}

/// 用户关掉了浏览器标签页时，重新打开同一个授权页
#[tauri::command]
pub fn auth_browser_reopen(app: AppHandle, state: State<'_, AppState>) -> AppResult<()> {
    let url = state.pending_login.lock().unwrap().as_ref().map(|p| p.url.clone());
    let url = url.ok_or_else(|| AppError::InvalidInput("当前没有进行中的登录".into()))?;
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| AppError::Internal(format!("无法打开浏览器：{e}")))
}

#[tauri::command]
pub async fn auth_restore(app: AppHandle, state: State<'_, AppState>) -> AppResult<Option<User>> {
    let Some(origin) = config::get_server(&app) else {
        return Ok(None);
    };
    session::restore(&state.client, &state.auth, &origin).await
}

#[tauri::command]
pub async fn auth_logout(app: AppHandle, state: State<'_, AppState>) -> AppResult<()> {
    let origin = config::require_server(&app)?;
    session::logout(&state.client, &state.auth, &origin).await
}

#[tauri::command]
pub async fn user_self(state: State<'_, AppState>) -> AppResult<User> {
    session::api_request(&state.client, &state.auth, Method::GET, "/api/user/self", None).await
}

/// 准备设备令牌（设计文档 5.1），返回令牌名
#[tauri::command]
pub async fn relay_prepare(app: AppHandle, state: State<'_, AppState>) -> AppResult<String> {
    let device_id = config::device_id(&app)?;
    Ok(relay::token::prepare(&state.client, &state.auth, &device_id).await?.name)
}

/// 模型列表。`refresh=false` 时返回本地缓存（可能为空），`true` 时从服务器拉取并更新缓存。
#[tauri::command]
pub async fn models_list(app: AppHandle, state: State<'_, AppState>, refresh: bool) -> AppResult<Vec<ModelInfo>> {
    if !refresh {
        let (origin, user_id) = session::current(&state.auth).await?;
        return state.db.list_models(&origin, user_id).await;
    }
    let device_id = config::device_id(&app)?;
    relay::refresh_models(&state.client, &state.auth, &state.db, &device_id).await
}

/// 用系统浏览器打开服务器上的网页，只接受站内路径
#[tauri::command]
pub fn open_web(app: AppHandle, path: String) -> AppResult<()> {
    if !path.starts_with('/') || path.starts_with("//") || path.contains('\\') {
        return Err(AppError::InvalidInput("无效的页面路径".into()));
    }
    let origin = config::require_server(&app)?;
    app.opener()
        .open_url(format!("{origin}{path}"), None::<&str>)
        .map_err(|e| AppError::Internal(e.to_string()))
}
