//! 所有 #[tauri::command]。返回值里永远不包含访问令牌、刷新令牌和 sk- Key。

use reqwest::Method;
use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;

use crate::auth::login::{self, LoginResult, ServerStatus};
use crate::auth::{AuthState, User, session};
use crate::config;
use crate::error::{AppError, AppResult};

pub struct AppState {
    pub client: reqwest::Client,
    pub auth: AuthState,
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

#[tauri::command]
pub async fn auth_login(
    app: AppHandle,
    state: State<'_, AppState>,
    username: String,
    password: String,
) -> AppResult<LoginResult> {
    let origin = config::require_server(&app)?;
    login::login(&app, &state.client, &state.auth, &origin, &username, &password).await
}

#[tauri::command]
pub async fn auth_verify(app: AppHandle, state: State<'_, AppState>, flow_token: String, code: String) -> AppResult<User> {
    let origin = config::require_server(&app)?;
    login::verify(&state.client, &state.auth, &origin, &flow_token, &code).await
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
