//! 对真实 new-api 的端到端测试，默认忽略。会读写系统钥匙串。
//! 运行：GOURDCHAT_E2E_SERVER=http://127.0.0.1:3300 GOURDCHAT_E2E_USER=xxx GOURDCHAT_E2E_PASS=xxx \
//!       cargo test e2e -- --ignored --test-threads=1

use std::sync::Arc;

use reqwest::Method;

use super::login::{self, LoginResult};
use super::{AuthState, User, now_secs, session};
use crate::error::AppError;
use crate::{http, secrets};

fn env(k: &str) -> String {
    std::env::var(k).unwrap_or_else(|_| panic!("缺少环境变量 {k}"))
}

async fn self_user(client: &reqwest::Client, state: &AuthState) -> Result<User, AppError> {
    session::api_request(client, state, Method::GET, "/api/user/self", None).await
}

async fn stored_refresh(origin: &str) -> Option<String> {
    secrets::load_session(origin).unwrap().map(|s| s.refresh_token)
}

#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn e2e_full_auth_flow() {
    let origin = env("GOURDCHAT_E2E_SERVER");
    let username = env("GOURDCHAT_E2E_USER");
    let password = env("GOURDCHAT_E2E_PASS");
    secrets::init_store().unwrap();
    secrets::delete_session(&origin).unwrap();

    let app = tauri::test::mock_app();
    let client = http::build_client();
    let state = Arc::new(AuthState::default());

    // 密码错误：服务端消息原样返回
    let err = login::login(app.handle(), &client, &state, &origin, &username, "wrong-password").await.unwrap_err();
    assert!(matches!(err, AppError::Api(_)), "{err:?}");
    println!("密码错误提示：{err}");

    // 登录（服务端开启密码加密时走 v2 加密）
    let res = login::login(app.handle(), &client, &state, &origin, &username, &password).await.unwrap();
    let LoginResult::LoggedIn { user } = res else { panic!("本测试账号不应开启两步验证") };
    assert_eq!(user.username, username);
    let refresh0 = stored_refresh(&origin).await.expect("钥匙串应有刷新令牌");

    // 访问令牌有效时直接调用
    assert_eq!(self_user(&client, &state).await.unwrap().id, user.id);

    // 1. 访问令牌临近过期：调用前自动刷新，刷新令牌轮换并写回钥匙串
    let token_before = {
        let mut g = state.session.lock().await;
        let s = g.as_mut().unwrap();
        s.access_expires_at = now_secs() + 10;
        s.access_token.clone()
    };
    self_user(&client, &state).await.unwrap();
    let refresh1 = stored_refresh(&origin).await.unwrap();
    assert_ne!(refresh0, refresh1, "刷新后刷新令牌应轮换");
    assert_ne!(token_before, state.session.lock().await.as_ref().unwrap().access_token);

    // 2. 访问令牌被服务端拒绝（401）：刷新一次后重试成功
    state.session.lock().await.as_mut().unwrap().access_token = "invalid-token".into();
    self_user(&client, &state).await.unwrap();

    // 3. 并发请求时只刷新一次（重复使用刷新令牌会被服务端判定为盗用并登出）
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

    // 4. 重启应用：内存清空，用钥匙串里的刷新令牌静默恢复
    *state.session.lock().await = None;
    let restored = session::restore(&client, &state, &origin).await.unwrap().expect("应恢复登录");
    assert_eq!(restored.id, user.id);

    // 5. 被轮换掉的旧刷新令牌不能再用：模拟另一台设备拿着旧令牌恢复
    let other = AuthState::default();
    secrets::save_session(&origin, &secrets::StoredSession { refresh_token: refresh0, sid: String::new(), user_id: user.id }).unwrap();
    assert!(session::restore(&client, &other, &origin).await.unwrap().is_none());
    assert!(stored_refresh(&origin).await.is_none(), "失效的会话应清出钥匙串");

    // 6. 重新登录后登出：钥匙串清空，服务端会话吊销
    let LoginResult::LoggedIn { .. } =
        login::login(app.handle(), &client, &state, &origin, &username, &password).await.unwrap()
    else {
        panic!()
    };
    let refresh_before_logout = stored_refresh(&origin).await.unwrap();
    session::logout(&client, &state, &origin).await.unwrap();
    assert!(stored_refresh(&origin).await.is_none());
    assert!(matches!(self_user(&client, &state).await, Err(AppError::Unauthenticated(_))));
    // 登出后旧刷新令牌在服务端也已失效
    let sid = refresh_before_logout.split('.').next().unwrap_or_default().to_owned();
    secrets::save_session(&origin, &secrets::StoredSession { refresh_token: refresh_before_logout, sid, user_id: user.id }).unwrap();
    assert!(session::restore(&client, &AuthState::default(), &origin).await.unwrap().is_none());
    secrets::delete_session(&origin).unwrap();
}

/// 以 RFC 6238 计算 30 秒步长的 6 位 TOTP
fn totp(secret_b32: &str, step: u64) -> String {
    use hmac::{Hmac, KeyInit, Mac};
    let key = base32_decode(secret_b32);
    let mut mac = Hmac::<sha1::Sha1>::new_from_slice(&key).unwrap();
    mac.update(&step.to_be_bytes());
    let h = mac.finalize().into_bytes();
    let o = (h[19] & 15) as usize;
    let n = u32::from_be_bytes([h[o] & 0x7f, h[o + 1], h[o + 2], h[o + 3]]) % 1_000_000;
    format!("{n:06}")
}

fn base32_decode(s: &str) -> Vec<u8> {
    let (mut bits, mut acc, mut out) = (0u32, 0u64, Vec::new());
    for c in s.trim_end_matches('=').chars() {
        let v = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567".find(c.to_ascii_uppercase()).unwrap() as u64;
        acc = (acc << 5) | v;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    out
}

/// 第一步：管理员建一个测试用户。之后由外部脚本往数据库写入 TOTP 密钥
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn e2e_2fa_step1_create_user() {
    let origin = env("GOURDCHAT_E2E_SERVER");
    secrets::init_store().unwrap();
    let app = tauri::test::mock_app();
    let client = http::build_client();
    let state = AuthState::default();
    login::login(app.handle(), &client, &state, &origin, &env("GOURDCHAT_E2E_USER"), &env("GOURDCHAT_E2E_PASS"))
        .await
        .unwrap();
    let body = serde_json::json!({"username": "e2e2fa", "password": env("GOURDCHAT_E2E_PASS"), "display_name": "e2e2fa"});
    let res: Result<serde_json::Value, _> = session::api_request(&client, &state, Method::POST, "/api/user/", Some(&body)).await;
    println!("创建用户：{res:?}");
    session::logout(&client, &state, &origin).await.unwrap();
}

/// 第二步：带两步验证登录
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn e2e_2fa_step2_login() {
    let origin = env("GOURDCHAT_E2E_SERVER");
    let secret = env("GOURDCHAT_E2E_TOTP_SECRET");
    secrets::init_store().unwrap();
    let app = tauri::test::mock_app();
    let client = http::build_client();
    let state = AuthState::default();
    let login_once = || login::login(app.handle(), &client, &state, &origin, "e2e2fa", "E2e-Pass-2026!");

    let LoginResult::NeedVerify { flow_token, expires_at } = login_once().await.unwrap() else {
        panic!("应要求两步验证")
    };
    assert!(expires_at > now_secs());
    assert!(state.session.lock().await.is_none(), "两步验证前不应建立会话");

    // 验证码错误：提示中文消息，flow_token 仍可继续用
    let err = login::verify(&client, &state, &origin, &flow_token, "000000").await.unwrap_err();
    println!("验证码错误提示：{err}");
    assert!(matches!(err, AppError::Api(_)), "{err:?}");

    let code = totp(&secret, now_secs() as u64 / 30);
    let user = login::verify(&client, &state, &origin, &flow_token, &code).await.unwrap();
    assert_eq!(user.username, "e2e2fa");
    assert!(stored_refresh(&origin).await.is_some());
    assert_eq!(self_user(&client, &state).await.unwrap().id, user.id);
    session::logout(&client, &state, &origin).await.unwrap();
}
