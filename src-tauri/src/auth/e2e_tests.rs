//! 对打了桌面端授权补丁的真实 new-api 的端到端测试，默认忽略。会读写系统钥匙串。
//! 测试里用 HTTP 请求模拟浏览器：网页密码登录 → 授权页调用 authorize → 跳转到本机回调。
//! 运行：GOURDCHAT_E2E_SERVER=http://127.0.0.1:3300 GOURDCHAT_E2E_USER=xxx GOURDCHAT_E2E_PASS=xxx \
//!       cargo test e2e -- --ignored --test-threads=1

use std::sync::Arc;
use std::time::Duration;

use reqwest::header::{AUTHORIZATION, LOCATION};
use reqwest::{Client, Method};
use serde_json::{Value, json};
use tokio::sync::oneshot;
use url::Url;

use super::login::{self, LOGIN_TIMEOUT};
use super::{AuthState, User, now_secs, session};
use crate::error::AppError;
use crate::{http, secrets};

fn env(k: &str) -> String {
    std::env::var(k).unwrap_or_else(|_| panic!("缺少环境变量 {k}"))
}

async fn self_user(client: &Client, state: &AuthState) -> Result<User, AppError> {
    session::api_request(client, state, Method::GET, "/api/user/self", None).await
}

async fn stored_refresh(origin: &str) -> Option<String> {
    secrets::load_session(origin).unwrap().map(|s| s.refresh_token)
}

/// 网页版的登录：返回网页会话的访问令牌
async fn web_login(client: &Client, origin: &str) -> String {
    let body: Value = client
        .post(format!("{origin}/api/user/login"))
        .json(&json!({"username": env("GOURDCHAT_E2E_USER"), "password": env("GOURDCHAT_E2E_PASS")}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    body["data"]["access_token"].as_str().expect("网页登录应成功（测试账号不能开两步验证）").to_owned()
}

fn query(url: &Url, name: &str) -> String {
    url.query_pairs().find(|(k, _)| k == name).map(|(_, v)| v.into_owned()).unwrap_or_default()
}

/// 浏览器在授权页上的动作
#[derive(Clone, Copy)]
enum Browser {
    Confirm,
    Cancel,
}

/// 模拟浏览器：授权页点确认或取消，然后跳转到本机回调。返回授权码和回调的 Location。
async fn act_in_browser(client: Client, origin: String, web_token: String, authorize_url: String, action: Browser) -> (String, String) {
    let url = Url::parse(&authorize_url).unwrap();
    let redirect_uri = query(&url, "redirect_uri");
    let state = query(&url, "state");
    let (code, callback) = match action {
        Browser::Confirm => {
            let body: Value = client
                .post(format!("{origin}/api/user/desktop/authorize"))
                .header(AUTHORIZATION, format!("Bearer {web_token}"))
                .json(&json!({
                    "redirect_uri": redirect_uri,
                    "code_challenge": query(&url, "code_challenge"),
                    "code_challenge_method": "S256",
                    "device_name": query(&url, "device"),
                }))
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            let code = body["data"]["code"].as_str().unwrap_or_else(|| panic!("授权失败：{body}")).to_owned();
            let callback = format!("{redirect_uri}?code={code}&state={state}");
            (code, callback)
        }
        Browser::Cancel => (String::new(), format!("{redirect_uri}?error=access_denied&state={state}")),
    };
    let resp = client.get(callback).send().await.unwrap();
    assert_eq!(resp.status(), 302);
    let location = resp.headers()[LOCATION].to_str().unwrap().to_owned();
    (code, location)
}

/// 完整的桌面端登录，返回用户、用掉的授权码和回调的 Location
async fn desktop_login(client: &Client, state: &AuthState, origin: &str, action: Browser) -> (Result<User, AppError>, String, String) {
    let web_token = web_login(client, origin).await;
    let (_keep, cancel) = oneshot::channel::<()>();
    let mut browser = None;
    let open = |url: &str| {
        browser = Some(tokio::spawn(act_in_browser(client.clone(), origin.to_owned(), web_token, url.to_owned(), action)));
        Ok(())
    };
    let result = login::browser_login(client, state, origin, "e2e-device", LOGIN_TIMEOUT, open, cancel).await;
    let (code, location) = browser.unwrap().await.unwrap();
    (result, code, location)
}

#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn e2e_browser_login_cancelled() {
    let origin = env("GOURDCHAT_E2E_SERVER");
    let client = http::build_client();
    let state = AuthState::default();
    let (result, _, location) = desktop_login(&client, &state, &origin, Browser::Cancel).await;
    assert!(matches!(result, Err(AppError::LoginCancelled(_))), "{result:?}");
    assert_eq!(location, format!("{origin}/desktop/authorize?done=cancelled"));
    assert!(state.session.lock().await.is_none());
}

#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn e2e_browser_login_full_flow() {
    let origin = env("GOURDCHAT_E2E_SERVER");
    secrets::init_store().unwrap();
    secrets::delete_session(&origin).unwrap();
    let client = http::build_client();
    let state = Arc::new(AuthState::default());

    // 网页确认后换到 desktop 会话，浏览器被带到完成页
    let (result, code, location) = desktop_login(&client, &state, &origin, Browser::Confirm).await;
    let user = result.unwrap();
    assert_eq!(user.username, env("GOURDCHAT_E2E_USER"));
    assert_eq!(location, format!("{origin}/desktop/authorize?done=1"));
    let refresh0 = stored_refresh(&origin).await.expect("钥匙串应有刷新令牌");

    // 授权码只能用一次
    let replay: Value = client
        .post(format!("{origin}/api/user/desktop/token"))
        .json(&json!({"code": code, "code_verifier": "a".repeat(43), "redirect_uri": "http://127.0.0.1:1024/callback"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(replay["success"], false);
    assert_eq!(replay["message_key"], "Authorization code is invalid or expired");

    // 网页"登录设备"里能看到 desktop 会话
    let sid = state.session.lock().await.as_ref().unwrap().sid.clone();
    let sessions: Value = session::api_request(&client, &state, Method::GET, "/api/user/sessions", None).await.unwrap();
    let listed = sessions.as_array().expect("会话列表").iter().find(|s| s["sid"] == sid.as_str()).cloned();
    let listed = listed.expect("会话列表里应有本机会话");
    assert_eq!(listed["login_method"], "desktop");
    assert!(listed["user_agent"].as_str().unwrap().starts_with("GourdChat Desktop (e2e-device)"));

    // 访问令牌临近过期：调用前自动刷新，刷新令牌轮换并写回钥匙串
    state.session.lock().await.as_mut().unwrap().access_expires_at = now_secs() + 10;
    self_user(&client, &state).await.unwrap();
    let refresh1 = stored_refresh(&origin).await.unwrap();
    assert_ne!(refresh0, refresh1, "刷新后刷新令牌应轮换");

    // 并发请求时只刷新一次
    state.session.lock().await.as_mut().unwrap().access_expires_at = 0;
    let tasks: Vec<_> = (0..6)
        .map(|_| {
            let (c, s) = (client.clone(), state.clone());
            tokio::spawn(async move { self_user(&c, &s).await })
        })
        .collect();
    for t in tasks {
        t.await.unwrap().expect("并发请求都应成功");
    }

    // 重启应用：用钥匙串里的刷新令牌静默恢复
    *state.session.lock().await = None;
    let restored = session::restore(&client, &state, &origin).await.unwrap().expect("应恢复登录");
    assert_eq!(restored.id, user.id);

    // 在网页"登录设备"里吊销本机会话后，桌面端回到登录页
    let web_token = web_login(&client, &origin).await;
    let revoked = client
        .delete(format!("{origin}/api/user/sessions/{sid}"))
        .header(AUTHORIZATION, format!("Bearer {web_token}"))
        .send()
        .await
        .unwrap();
    assert!(revoked.status().is_success());
    state.session.lock().await.as_mut().unwrap().access_expires_at = 0;
    assert!(matches!(self_user(&client, &state).await, Err(AppError::Unauthenticated(_))));
    assert!(stored_refresh(&origin).await.is_none(), "吊销的会话应清出钥匙串");

    // 重新登录后登出：钥匙串清空，服务端会话失效
    let (result, _, _) = desktop_login(&client, &state, &origin, Browser::Confirm).await;
    result.unwrap();
    session::logout(&client, &state, &origin).await.unwrap();
    assert!(stored_refresh(&origin).await.is_none());
    assert!(matches!(self_user(&client, &state).await, Err(AppError::Unauthenticated(_))));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn e2e_unpatched_server_is_reported() {
    // 对未打补丁的服务器运行：GOURDCHAT_E2E_UNPATCHED=http://127.0.0.1:3301
    let Ok(origin) = std::env::var("GOURDCHAT_E2E_UNPATCHED") else { return };
    let client = http::build_client();
    let (_keep, cancel) = oneshot::channel::<()>();
    let open = |url: &str| {
        let url = Url::parse(url).unwrap();
        let callback = format!("{}?code=x&state={}", query(&url, "redirect_uri"), query(&url, "state"));
        let c = client.clone();
        tokio::spawn(async move { c.get(callback).send().await });
        Ok(())
    };
    let result = login::browser_login(&client, &AuthState::default(), &origin, "", Duration::from_secs(30), open, cancel).await;
    assert!(matches!(result, Err(AppError::Unsupported(_))), "{result:?}");
}
