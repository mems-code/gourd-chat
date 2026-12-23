//! 刷新、登出、启动恢复，以及带鉴权的 /api 请求封装（设计文档 4.3、4.4）

use reqwest::header::{AUTHORIZATION, COOKIE, ORIGIN};
use reqwest::{Client, Method, StatusCode};
use serde::de::DeserializeOwned;

use super::cookie::{REFRESH_COOKIE, extract_refresh};
use super::{AuthData, AuthState, Session, User, now_secs};
use crate::error::{AppError, AppResult};
use crate::http;
use crate::secrets::{self, StoredSession};

/// 距离过期不到这么多秒就先刷新
const REFRESH_MARGIN_SECS: i64 = 60;

/// 登录 / 两步验证 / 刷新成功后，保存刷新令牌并建立内存会话
pub async fn establish(
    state: &AuthState,
    origin: &str,
    data: AuthData,
    headers: &reqwest::header::HeaderMap,
) -> AppResult<User> {
    let refresh_token = extract_refresh(headers)
        .ok_or_else(|| AppError::Internal("服务器响应缺少刷新令牌 Cookie".into()))?;
    secrets::save_session(
        origin,
        &StoredSession { refresh_token: refresh_token.clone(), sid: data.session.sid.clone(), user_id: data.user.id },
    )?;
    *state.session.lock().await = Some(Session {
        origin: origin.to_owned(),
        access_token: data.access_token,
        access_expires_at: data.access_expires_at,
        sid: data.session.sid,
        refresh_token,
        user_id: data.user.id,
    });
    Ok(data.user)
}

/// 清掉内存和钥匙串里的登录态
async fn drop_session(state: &AuthState, origin: &str) -> AppResult<()> {
    *state.session.lock().await = None;
    secrets::delete_session(origin)
}

/// 调用刷新接口。调用方必须持有 `refresh_lock`。
async fn refresh_with(client: &Client, state: &AuthState, origin: &str, stored: &StoredSession) -> AppResult<User> {
    let req = client
        .post(format!("{origin}/api/user/auth/refresh"))
        .header(COOKIE, format!("{REFRESH_COOKIE}={}", stored.refresh_token))
        .header("X-Auth-Session", &stored.sid)
        .header(ORIGIN, origin);
    let resp = http::send::<AuthData>(req).await?;
    let code = resp.body.code.clone().unwrap_or_default();
    match resp.status {
        // 令牌失效、会话被吊销、刷新令牌被重复使用：都只能重新登录
        StatusCode::UNAUTHORIZED | StatusCode::CONFLICT => {
            drop_session(state, origin).await?;
            return Err(AppError::unauthenticated());
        }
        StatusCode::FORBIDDEN if code == "AUTH_ORIGIN_FORBIDDEN" => {
            return Err(AppError::Api(
                "服务器拒绝了客户端的请求来源，请检查 new-api 的 SessionCookieTrustedURLs 设置".into(),
            ));
        }
        _ => {}
    }
    let headers = resp.headers.clone();
    let data = resp.into_data()?;
    establish(state, origin, data, &headers).await
}

/// 启动时静默刷新。没有保存的会话或会话已失效返回 None；网络错误原样返回，不清钥匙串。
pub async fn restore(client: &Client, state: &AuthState, origin: &str) -> AppResult<Option<User>> {
    let _guard = state.refresh_lock.lock().await;
    let Some(stored) = secrets::load_session(origin)? else {
        return Ok(None);
    };
    match refresh_with(client, state, origin, &stored).await {
        Ok(user) => Ok(Some(user)),
        Err(AppError::Unauthenticated(_)) => Ok(None),
        Err(e) => Err(e),
    }
}

/// 取一个可用的访问令牌。`stale` 是刚被服务端判定 401 的令牌，传入时强制刷新。
async fn access_token(client: &Client, state: &AuthState, stale: Option<&str>) -> AppResult<(String, String)> {
    let usable = |s: &Session| match stale {
        Some(t) => s.access_token != t,
        None => s.access_expires_at - now_secs() > REFRESH_MARGIN_SECS,
    };
    {
        let guard = state.session.lock().await;
        let s = guard.as_ref().ok_or_else(AppError::unauthenticated)?;
        if usable(s) {
            return Ok((s.origin.clone(), s.access_token.clone()));
        }
    }
    // 单飞：拿到锁后再检查一次，别的请求可能已经刷新过了
    let _guard = state.refresh_lock.lock().await;
    let (origin, stored) = {
        let guard = state.session.lock().await;
        let s = guard.as_ref().ok_or_else(AppError::unauthenticated)?;
        if usable(s) {
            return Ok((s.origin.clone(), s.access_token.clone()));
        }
        let stored = StoredSession { refresh_token: s.refresh_token.clone(), sid: s.sid.clone(), user_id: s.user_id };
        (s.origin.clone(), stored)
    };
    refresh_with(client, state, &origin, &stored).await?;
    let guard = state.session.lock().await;
    let s = guard.as_ref().ok_or_else(AppError::unauthenticated)?;
    Ok((s.origin.clone(), s.access_token.clone()))
}

/// 当前登录的服务器源和用户 ID
pub async fn current(state: &AuthState) -> AppResult<(String, i64)> {
    let guard = state.session.lock().await;
    let s = guard.as_ref().ok_or_else(AppError::unauthenticated)?;
    Ok((s.origin.clone(), s.user_id))
}

/// 带访问令牌调用 /api/*；收到 401 时刷新一次再重试一次
pub async fn api_request<T: DeserializeOwned>(
    client: &Client,
    state: &AuthState,
    method: Method,
    path: &str,
    body: Option<&serde_json::Value>,
) -> AppResult<T> {
    let mut stale: Option<String> = None;
    loop {
        let (origin, token) = access_token(client, state, stale.as_deref()).await?;
        let mut req = client
            .request(method.clone(), format!("{origin}{path}"))
            .header(AUTHORIZATION, format!("Bearer {token}"));
        if let Some(b) = body {
            req = req.json(b);
        }
        let resp = http::send::<T>(req).await?;
        if resp.status == StatusCode::UNAUTHORIZED && stale.is_none() {
            stale = Some(token);
            continue;
        }
        return resp.into_data();
    }
}

/// 登出：通知服务端吊销会话，不论结果都清掉本地登录态
pub async fn logout(client: &Client, state: &AuthState, origin: &str) -> AppResult<()> {
    let _guard = state.refresh_lock.lock().await;
    let session = state.session.lock().await.take();
    if let Some(s) = session {
        let req = client
            .post(format!("{}/api/user/auth/logout", s.origin))
            .header(AUTHORIZATION, format!("Bearer {}", s.access_token))
            .header(COOKIE, format!("{REFRESH_COOKIE}={}", s.refresh_token))
            .header("X-Auth-Session", &s.sid)
            .header(ORIGIN, &s.origin);
        let _ = req.send().await;
        secrets::delete_session(&s.origin)?;
    }
    secrets::delete_session(origin)
}
