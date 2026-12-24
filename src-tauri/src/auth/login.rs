//! 浏览器授权登录（设计文档 4.2）：PKCE + 本机回调，换取独立的 desktop 登录会话

use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use url::Url;

use super::{AuthData, AuthState, User, session};
use crate::error::{AppError, AppResult};
use crate::http;

/// 等待用户在浏览器里完成授权的时间
pub const LOGIN_TIMEOUT: Duration = Duration::from_secs(5 * 60);
/// 单个回调连接读完请求头的时间
const REQUEST_READ_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_REQUEST_HEAD: usize = 8 * 1024;

/// `/api/status` 里客户端关心的字段
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ServerStatus {
    #[serde(default)]
    pub system_name: String,
    #[serde(default)]
    pub logo: String,
    #[serde(default)]
    pub register_enabled: bool,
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
    /// quota_display_type=CNY 时的美元汇率
    #[serde(default)]
    pub usd_exchange_rate: f64,
}

pub async fn fetch_status(client: &Client, origin: &str) -> AppResult<ServerStatus> {
    http::send::<ServerStatus>(client.get(format!("{origin}/api/status")))
        .await?
        .into_data()
}

/// 一次登录用的随机值。verifier 只留在本进程，从不出现在 URL 里。
pub struct Pkce {
    pub verifier: String,
    pub challenge: String,
    pub state: String,
}

impl Pkce {
    pub fn generate() -> Self {
        let verifier = URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>());
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let state = URL_SAFE_NO_PAD.encode(rand::random::<[u8; 16]>());
        Pkce { verifier, challenge, state }
    }
}

pub fn authorize_url(origin: &str, redirect_uri: &str, pkce: &Pkce, device: &str) -> AppResult<String> {
    let mut url = Url::parse(&format!("{origin}/desktop/authorize")).map_err(|e| AppError::Internal(e.to_string()))?;
    url.query_pairs_mut()
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("state", &pkce.state)
        .append_pair("code_challenge", &pkce.challenge)
        .append_pair("device", device);
    Ok(url.into())
}

/// 本机主机名，只用于在网页"登录设备"里区分设备
pub fn device_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control())
        .take(64)
        .collect()
}

enum Callback {
    Code(String),
    Denied,
}

/// 处理一个回调连接。返回 None 表示这个请求不是本次登录的回调，继续等待。
async fn handle_connection(mut stream: TcpStream, expected_state: &str, origin: &str) -> Option<Callback> {
    let mut buf = Vec::with_capacity(1024);
    let read_head = async {
        let mut chunk = [0u8; 1024];
        while !buf.windows(4).any(|w| w == b"\r\n\r\n") && buf.len() < MAX_REQUEST_HEAD {
            let n = stream.read(&mut chunk).await.ok()?;
            if n == 0 {
                return None;
            }
            buf.extend_from_slice(&chunk[..n]);
        }
        Some(())
    };
    tokio::time::timeout(REQUEST_READ_TIMEOUT, read_head).await.ok()??;

    let head = String::from_utf8_lossy(&buf);
    let target = head
        .lines()
        .next()
        .and_then(|line| line.strip_prefix("GET "))
        .and_then(|rest| rest.split(' ').next())
        .unwrap_or_default();
    let parsed = Url::parse(&format!("http://127.0.0.1{target}")).ok();
    let Some(url) = parsed.filter(|u| u.path() == "/callback") else {
        respond(&mut stream, "404 Not Found", None).await;
        return None;
    };
    let param = |name: &str| url.query_pairs().find(|(k, _)| k == name).map(|(_, v)| v.into_owned());
    if param("state").as_deref() != Some(expected_state) {
        respond(&mut stream, "400 Bad Request", None).await;
        return None;
    }
    if param("error").is_some() {
        respond(&mut stream, "302 Found", Some(&format!("{origin}/desktop/authorize?done=cancelled"))).await;
        return Some(Callback::Denied);
    }
    match param("code").filter(|c| !c.is_empty()) {
        Some(code) => {
            respond(&mut stream, "302 Found", Some(&format!("{origin}/desktop/authorize?done=1"))).await;
            Some(Callback::Code(code))
        }
        None => {
            respond(&mut stream, "400 Bad Request", None).await;
            None
        }
    }
}

async fn respond(stream: &mut TcpStream, status: &str, location: Option<&str>) {
    let location = location.map(|l| format!("Location: {l}\r\n")).unwrap_or_default();
    let response = format!(
        "HTTP/1.1 {status}\r\n{location}Content-Length: 0\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n"
    );
    let _ = stream.write_all(response.as_bytes()).await;
    let _ = stream.shutdown().await;
}

async fn wait_for_callback(listener: &TcpListener, expected_state: &str, origin: &str) -> AppResult<Callback> {
    loop {
        let (stream, _) = listener
            .accept()
            .await
            .map_err(|_| AppError::Internal("本机登录回调异常中断".into()))?;
        if let Some(callback) = handle_connection(stream, expected_state, origin).await {
            return Ok(callback);
        }
    }
}

async fn exchange_code(
    client: &Client,
    state: &AuthState,
    origin: &str,
    code: &str,
    pkce: &Pkce,
    redirect_uri: &str,
) -> AppResult<User> {
    let req = client
        .post(format!("{origin}/api/user/desktop/token"))
        .json(&json!({"code": code, "code_verifier": pkce.verifier, "redirect_uri": redirect_uri}));
    let resp = http::send::<AuthData>(req).await.map_err(|e| match e {
        AppError::Network(m) if m.contains("HTTP 404") => unsupported(),
        other => other,
    })?;
    if resp.status == StatusCode::NOT_FOUND {
        return Err(unsupported());
    }
    let headers = resp.headers.clone();
    if !resp.body.success {
        return Err(AppError::Api(resp.body.error_message(resp.status)));
    }
    session::establish(state, origin, resp.into_data()?, &headers).await
}

fn unsupported() -> AppError {
    AppError::Unsupported("该服务器不支持桌面端登录，请联系管理员升级".into())
}

/// 完整的浏览器登录。`open` 拿到授权页地址后负责打开浏览器；`cancel` 收到消息或被丢弃都会结束等待。
pub async fn browser_login(
    client: &Client,
    state: &AuthState,
    origin: &str,
    device: &str,
    timeout: Duration,
    open: impl FnOnce(&str) -> AppResult<()>,
    cancel: oneshot::Receiver<()>,
) -> AppResult<User> {
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|_| AppError::Internal("无法启动本机登录回调".into()))?;
    let port = listener
        .local_addr()
        .map_err(|_| AppError::Internal("无法启动本机登录回调".into()))?
        .port();
    let redirect_uri = format!("http://127.0.0.1:{port}/callback");
    let pkce = Pkce::generate();
    open(&authorize_url(origin, &redirect_uri, &pkce, device)?)?;

    let callback = tokio::select! {
        result = wait_for_callback(&listener, &pkce.state, origin) => result?,
        _ = tokio::time::sleep(timeout) => return Err(AppError::LoginTimeout("登录超时，请重试".into())),
        _ = cancel => return Err(AppError::LoginCancelled("已取消登录".into())),
    };
    drop(listener);
    match callback {
        Callback::Denied => Err(AppError::LoginCancelled("已取消登录".into())),
        Callback::Code(code) => exchange_code(client, state, origin, &code, &pkce, &redirect_uri).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORIGIN: &str = "https://api.example.org";

    fn query(url: &Url, name: &str) -> String {
        url.query_pairs().find(|(k, _)| k == name).map(|(_, v)| v.into_owned()).unwrap_or_default()
    }

    /// 以浏览器身份请求本机回调，返回状态码和 Location
    async fn hit(client: &Client, url: String) -> (u16, String) {
        let resp = client.get(url).send().await.unwrap();
        let location = resp.headers().get("location").map(|v| v.to_str().unwrap().to_owned()).unwrap_or_default();
        (resp.status().as_u16(), location)
    }

    #[test]
    fn pkce_challenge_is_s256_of_verifier() {
        let pkce = Pkce::generate();
        assert_eq!(pkce.verifier.len(), 43);
        assert_eq!(pkce.state.len(), 22);
        assert_eq!(pkce.challenge, URL_SAFE_NO_PAD.encode(Sha256::digest(pkce.verifier.as_bytes())));
        assert_ne!(pkce.verifier, Pkce::generate().verifier);
    }

    #[test]
    fn authorize_url_carries_loopback_redirect_and_challenge_but_not_verifier() {
        let pkce = Pkce::generate();
        let url = Url::parse(&authorize_url(ORIGIN, "http://127.0.0.1:5000/callback", &pkce, "My PC & 1").unwrap()).unwrap();
        assert_eq!(url.path(), "/desktop/authorize");
        assert_eq!(query(&url, "redirect_uri"), "http://127.0.0.1:5000/callback");
        assert_eq!(query(&url, "code_challenge"), pkce.challenge);
        assert_eq!(query(&url, "state"), pkce.state);
        assert_eq!(query(&url, "device"), "My PC & 1");
        assert!(!url.as_str().contains(&pkce.verifier));
    }

    /// 错误的 state 和无关路径不会结束等待；网页上取消会带浏览器去取消页
    #[tokio::test]
    async fn callback_ignores_foreign_requests_and_reports_denial() {
        let client = http::build_client();
        let (_keep, cancel) = oneshot::channel::<()>();
        let (seen_tx, seen_rx) = oneshot::channel();
        let open = |url: &str| {
            let url = Url::parse(url).unwrap();
            let (redirect, state) = (query(&url, "redirect_uri"), query(&url, "state"));
            let base = redirect.trim_end_matches("/callback").to_owned();
            let c = client.clone();
            tokio::spawn(async move {
                let favicon = hit(&c, format!("{base}/favicon.ico")).await;
                let forged = hit(&c, format!("{redirect}?code=stolen&state=forged")).await;
                let denied = hit(&c, format!("{redirect}?error=access_denied&state={state}")).await;
                let _ = seen_tx.send((favicon, forged, denied));
            });
            Ok(())
        };
        let result = browser_login(&client, &AuthState::default(), ORIGIN, "", LOGIN_TIMEOUT, open, cancel).await;
        assert!(matches!(result, Err(AppError::LoginCancelled(_))), "{result:?}");
        let (favicon, forged, denied) = seen_rx.await.unwrap();
        assert_eq!(favicon.0, 404);
        assert_eq!(forged.0, 400);
        assert_eq!(denied, (302, format!("{ORIGIN}/desktop/authorize?done=cancelled")));
    }

    #[tokio::test]
    async fn cancel_and_timeout_end_the_wait() {
        let client = http::build_client();
        let (cancel_tx, cancel) = oneshot::channel::<()>();
        cancel_tx.send(()).unwrap();
        let result = browser_login(&client, &AuthState::default(), ORIGIN, "", LOGIN_TIMEOUT, |_| Ok(()), cancel).await;
        assert!(matches!(result, Err(AppError::LoginCancelled(_))), "{result:?}");

        let (_keep, cancel) = oneshot::channel::<()>();
        let timeout = Duration::from_millis(50);
        let result = browser_login(&client, &AuthState::default(), ORIGIN, "", timeout, |_| Ok(()), cancel).await;
        assert!(matches!(result, Err(AppError::LoginTimeout(_))), "{result:?}");
    }
}
