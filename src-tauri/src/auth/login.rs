//! 密码登录和两步验证（设计文档 4.2、4.5、4.6）

use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::{AppHandle, Runtime};

use super::{AuthData, AuthState, User, crypto, session, turnstile};
use crate::error::{AppError, AppResult};
use crate::http;

/// `/api/status` 里客户端关心的字段
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ServerStatus {
    #[serde(default)]
    pub system_name: String,
    #[serde(default)]
    pub logo: String,
    #[serde(default)]
    pub password_login_enabled: bool,
    #[serde(default)]
    pub password_login_encryption_enabled: bool,
    #[serde(default)]
    pub register_enabled: bool,
    #[serde(default)]
    pub turnstile_check: bool,
    #[serde(default)]
    pub quota_per_unit: f64,
    #[serde(default)]
    pub display_in_currency: bool,
    #[serde(default)]
    pub quota_display_type: String,
    #[serde(default)]
    pub custom_currency_symbol: String,
    #[serde(default)]
    pub custom_currency_exchange_rate: f64,
}

pub async fn fetch_status(client: &Client, origin: &str) -> AppResult<ServerStatus> {
    http::send::<ServerStatus>(client.get(format!("{origin}/api/status")))
        .await?
        .into_data()
}

#[derive(Debug, Deserialize)]
struct MethodOption {
    method: String,
    #[serde(default)]
    available: bool,
}

/// 登录接口 data：要么直接是会话，要么是两步验证挑战
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum LoginData {
    Challenge {
        require_verification: bool,
        flow_token: String,
        #[serde(default)]
        expires_at: i64,
        #[serde(default)]
        methods: Vec<MethodOption>,
    },
    Session(AuthData),
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LoginResult {
    LoggedIn { user: User },
    NeedVerify { flow_token: String, expires_at: i64 },
}

#[derive(Deserialize)]
struct EncryptionKey {
    #[serde(default)]
    enabled: bool,
    #[serde(default)]
    kid: String,
    #[serde(default)]
    public_key: String,
}

async fn login_body(client: &Client, origin: &str, status: &ServerStatus, username: &str, password: &str) -> AppResult<serde_json::Value> {
    if !status.password_login_encryption_enabled {
        return Ok(json!({"username": username, "password": password}));
    }
    let key = http::send::<EncryptionKey>(client.get(format!("{origin}/api/user/login/encryption-key")))
        .await?
        .into_data()?;
    if !key.enabled || key.kid.is_empty() || key.public_key.is_empty() {
        return Ok(json!({"username": username, "password": password}));
    }
    let encrypted = crypto::encrypt_password_v2(password, &key.public_key, &key.kid)?;
    Ok(json!({"username": username, "password_encrypted": encrypted, "encryption_key_id": key.kid}))
}

pub async fn login<R: Runtime>(
    app: &AppHandle<R>,
    client: &Client,
    state: &AuthState,
    origin: &str,
    username: &str,
    password: &str,
) -> AppResult<LoginResult> {
    let username = username.trim();
    if username.is_empty() || password.is_empty() {
        return Err(AppError::InvalidInput("请输入用户名和密码".into()));
    }
    let status = fetch_status(client, origin).await?;
    if !status.password_login_enabled {
        return Err(AppError::PasswordLoginDisabled("当前服务器未开放密码登录".into()));
    }
    let body = login_body(client, origin, &status, username, password).await?;

    let mut req = client.post(format!("{origin}/api/user/login")).json(&body);
    if status.turnstile_check {
        // 每次登录都重新验证：token 一次性，密码错误也会消耗掉
        let token = turnstile::obtain_token(app, origin).await?;
        req = req.query(&[("turnstile", token)]);
    }
    let resp = http::send::<LoginData>(req).await?;
    let headers = resp.headers.clone();
    if !resp.body.success {
        return Err(AppError::Api(resp.body.error_message(resp.status)));
    }
    match resp.into_data()? {
        LoginData::Challenge { require_verification: true, flow_token, expires_at, methods } => {
            let has_2fa = methods.iter().any(|m| m.method == "2fa" && m.available);
            if !has_2fa {
                return Err(AppError::PasskeyOnly("该账号只能用 Passkey 登录，客户端暂不支持，请在网页登录".into()));
            }
            Ok(LoginResult::NeedVerify { flow_token, expires_at })
        }
        LoginData::Challenge { .. } => Err(AppError::Internal("服务器响应格式不正确".into())),
        LoginData::Session(data) => {
            let user = session::establish(state, origin, data, &headers).await?;
            Ok(LoginResult::LoggedIn { user })
        }
    }
}

pub async fn verify(client: &Client, state: &AuthState, origin: &str, flow_token: &str, code: &str) -> AppResult<User> {
    let code = code.trim();
    if code.is_empty() {
        return Err(AppError::InvalidInput("请输入验证码".into()));
    }
    let req = client
        .post(format!("{origin}/api/user/login/verify"))
        .json(&json!({"flow_token": flow_token, "method": "2fa", "code": code}));
    let resp = http::send::<AuthData>(req).await?;
    let headers = resp.headers.clone();
    if !resp.body.success {
        return Err(AppError::Api(resp.body.error_message(resp.status)));
    }
    let data = resp.into_data()?;
    session::establish(state, origin, data, &headers).await
}
