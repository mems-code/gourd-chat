//! 所有 #[tauri::command]。返回值里永远不包含访问令牌、刷新令牌和 sk- Key。

use reqwest::Method;
use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};
use tokio_util::sync::CancellationToken;
use tokio::sync::oneshot;
use tauri_plugin_opener::OpenerExt;

use crate::auth::login::{self, ServerStatus};
use crate::auth::{AuthState, User, session};
use crate::config;
use crate::db::{Conversation, Db, Owner, StoredMessage};
use crate::error::{AppError, AppResult};
use crate::relay::chat::{ChatEvent, EFFORTS};
use crate::relay::{self, models::ModelInfo};

pub struct AppState {
    pub client: reqwest::Client,
    pub auth: AuthState,
    pub db: Db,
    pub pending_login: std::sync::Mutex<Option<PendingLogin>>,
    /// 进行中的聊天请求：请求 ID → 取消令牌
    pub chats: std::sync::Mutex<std::collections::HashMap<String, CancellationToken>>,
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

/// 当前登录账号，会话数据按它隔离
async fn owner(state: &AppState) -> AppResult<Owner> {
    let (origin, user_id) = session::current(&state.auth).await?;
    Ok(Owner { origin, user_id })
}

/// 流式聊天（设计文档 7.1、7.2、8）。`text` 是新的用户消息，为空表示对会话最后一条用户消息重新生成。
/// 历史从本地数据库读，消息由这里写入；结果全部通过 `on_event` 推送，第一个事件是 Started，
/// 结束事件在最终内容写库之后才发出，生成结束后命令才返回。
/// `effort` 为空时请求里不带思考档位；模型支持哪些档位只由前端判断，这里只校验取值。
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn chat_send(
    app: AppHandle,
    state: State<'_, AppState>,
    request_id: String,
    conversation_id: String,
    model: String,
    effort: Option<String>,
    text: Option<String>,
    on_event: Channel<ChatEvent>,
) -> AppResult<()> {
    if request_id.is_empty() || request_id.len() > 64 {
        return Err(AppError::InvalidInput("无效的请求 ID".into()));
    }
    if model.trim().is_empty() {
        return Err(AppError::InvalidInput("没有选择模型".into()));
    }
    if effort.as_deref().is_some_and(|e| !EFFORTS.contains(&e)) {
        return Err(AppError::InvalidInput("无效的思考档位".into()));
    }
    if text.as_ref().is_some_and(|t| t.trim().is_empty()) {
        return Err(AppError::InvalidInput("消息不能为空".into()));
    }
    let device_id = config::device_id(&app)?;
    let owner = owner(&state).await?;
    let cancel = CancellationToken::new();
    {
        let mut chats = state.chats.lock().unwrap();
        if chats.contains_key(&request_id) {
            return Err(AppError::InvalidInput("请求 ID 重复".into()));
        }
        chats.insert(request_id.clone(), cancel.clone());
    }
    let mut emit = |e: ChatEvent| {
        // 前端页面关闭后 send 会失败，此时继续读完也没有意义，直接取消
        if on_event.send(e).is_err() {
            cancel.cancel();
        }
    };
    let result = relay::send_persisted(
        &state.client,
        &state.auth,
        &state.db,
        &device_id,
        owner,
        conversation_id,
        &model,
        effort.as_deref(),
        text,
        &cancel,
        &mut emit,
    )
    .await;
    state.chats.lock().unwrap().remove(&request_id);
    result
}

#[tauri::command]
pub async fn conv_list(state: State<'_, AppState>, keyword: Option<String>) -> AppResult<Vec<Conversation>> {
    state.db.conv_list(owner(&state).await?, keyword).await
}

#[tauri::command]
pub async fn conv_create(state: State<'_, AppState>, model_id: Option<String>) -> AppResult<Conversation> {
    state.db.conv_create(owner(&state).await?, model_id).await
}

#[tauri::command]
pub async fn conv_rename(state: State<'_, AppState>, id: String, title: String) -> AppResult<()> {
    state.db.conv_rename(owner(&state).await?, id, title).await
}

#[tauri::command]
pub async fn conv_set_model(state: State<'_, AppState>, id: String, model_id: String) -> AppResult<()> {
    state.db.conv_set_model(owner(&state).await?, id, model_id).await
}

#[tauri::command]
pub async fn conv_delete(state: State<'_, AppState>, id: String) -> AppResult<()> {
    state.db.conv_delete(owner(&state).await?, id).await
}

#[tauri::command]
pub async fn msg_list(state: State<'_, AppState>, conversation_id: String) -> AppResult<Vec<StoredMessage>> {
    state.db.msg_list(owner(&state).await?, conversation_id).await
}

#[tauri::command]
pub async fn msg_delete(state: State<'_, AppState>, id: String) -> AppResult<()> {
    state.db.msg_delete(owner(&state).await?, id).await
}

/// 停止生成。请求已经结束时什么也不做。
#[tauri::command]
pub fn chat_cancel(state: State<'_, AppState>, request_id: String) {
    if let Some(cancel) = state.chats.lock().unwrap().get(&request_id) {
        cancel.cancel();
    }
}

/// 检查消息里的链接能不能交给系统浏览器：只接受 http(s)，拒绝带用户名密码的地址
pub fn external_url(raw: &str) -> AppResult<url::Url> {
    let invalid = || AppError::InvalidInput("不支持打开这个链接".into());
    let url = url::Url::parse(raw.trim()).map_err(|_| invalid())?;
    if !matches!(url.scheme(), "http" | "https") || !url.username().is_empty() || url.password().is_some() || url.host().is_none() {
        return Err(invalid());
    }
    Ok(url)
}

/// 用系统浏览器打开消息里的链接（设计文档 9、11）
#[tauri::command]
pub fn open_external(app: AppHandle, url: String) -> AppResult<()> {
    let url = external_url(&url)?;
    app.opener()
        .open_url(url.as_str(), None::<&str>)
        .map_err(|e| AppError::Internal(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::external_url;

    #[test]
    fn external_url_rules() {
        assert!(external_url("https://example.com/a?b=1").is_ok());
        assert!(external_url("http://example.com").is_ok());
        for bad in ["file:///C:/x", "javascript:alert(1)", "https://u:p@example.com", "https://u@example.com", "mailto:a@b.c", "foo"] {
            assert!(external_url(bad).is_err(), "{bad}");
        }
    }
}
