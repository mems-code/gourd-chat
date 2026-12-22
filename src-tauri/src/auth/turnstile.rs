//! 设计文档 4.6：在中转站域名下的静态验证页里完成 Turnstile，从跳转地址取回 token。

use std::sync::{Arc, Mutex};
use std::time::Duration;

use tauri::{AppHandle, Manager, Runtime, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tokio::sync::oneshot;
use url::Url;

use crate::error::{AppError, AppResult};

const WINDOW_LABEL: &str = "turnstile";
const PAGE_PATH: &str = "/desktop/turnstile.html";
const DONE_PATH: &str = "/desktop/turnstile-done";
const TIMEOUT: Duration = Duration::from_secs(180);

enum Outcome {
    Token(String),
    /// 验证页报告的错误，例如服务端没配 site key
    PageError(String),
    Closed,
}

/// 从 `https://<origin>/desktop/turnstile-done#t=<token>` 里解析结果；不是回调地址返回 None
fn parse_done(origin: &str, url: &Url) -> Option<Outcome> {
    if url.origin().ascii_serialization() != origin || url.path() != DONE_PATH {
        return None;
    }
    let fragment = url.fragment().unwrap_or("");
    let mut token = None;
    let mut error = None;
    for (k, v) in url::form_urlencoded::parse(fragment.as_bytes()) {
        match k.as_ref() {
            "t" if !v.is_empty() => token = Some(v.into_owned()),
            "e" => error = Some(v.into_owned()),
            _ => {}
        }
    }
    Some(match (token, error) {
        (Some(t), _) => Outcome::Token(t),
        (None, Some(e)) => Outcome::PageError(e),
        (None, None) => Outcome::PageError("验证页没有返回 token".into()),
    })
}

/// 弹出验证窗口，返回一次性的 Turnstile token。每次登录都重新调用，不缓存。
pub async fn obtain_token<R: Runtime>(app: &AppHandle<R>, origin: &str) -> AppResult<String> {
    if let Some(old) = app.get_webview_window(WINDOW_LABEL) {
        let _ = old.destroy();
    }
    let page = Url::parse(&format!("{origin}{PAGE_PATH}"))
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let (tx, rx) = oneshot::channel::<Outcome>();
    let tx = Arc::new(Mutex::new(Some(tx)));
    let send = {
        let tx = tx.clone();
        move |o: Outcome| {
            if let Some(tx) = tx.lock().ok().and_then(|mut g| g.take()) {
                let _ = tx.send(o);
            }
        }
    };

    let nav_origin = origin.to_owned();
    let nav_send = send.clone();
    let mut builder = WebviewWindowBuilder::new(app, WINDOW_LABEL, WebviewUrl::External(page))
        .title("人机验证")
        .inner_size(420.0, 520.0)
        .resizable(false)
        .minimizable(false)
        .maximizable(false)
        .on_navigation(move |url| match parse_done(&nav_origin, url) {
            Some(outcome) => {
                nav_send(outcome);
                false // 阻止跳转，turnstile-done 不需要真实存在
            }
            None => true,
        });
    if let Some(main) = app.get_webview_window("main") {
        builder = builder.parent(&main)?;
    }
    let window = builder.build()?;

    let close_send = send.clone();
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed) {
            close_send(Outcome::Closed);
        }
    });

    let result = tokio::time::timeout(TIMEOUT, rx).await;
    let _ = window.destroy();

    match result {
        Ok(Ok(Outcome::Token(t))) => Ok(t),
        Ok(Ok(Outcome::PageError(e))) => Err(AppError::TurnstileUnavailable(format!("人机验证页面出错：{e}"))),
        Ok(Ok(Outcome::Closed)) | Ok(Err(_)) | Err(_) => {
            Err(AppError::TurnstileCancelled("人机验证未完成".into()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(u: &str) -> Option<Outcome> {
        parse_done("https://api.example.com", &Url::parse(u).unwrap())
    }

    #[test]
    fn done_url() {
        match parse("https://api.example.com/desktop/turnstile-done#t=0.abc%2Bdef") {
            Some(Outcome::Token(t)) => assert_eq!(t, "0.abc+def"),
            _ => panic!(),
        }
        assert!(matches!(
            parse("https://api.example.com/desktop/turnstile-done#e=no%20key"),
            Some(Outcome::PageError(e)) if e == "no key"
        ));
    }

    #[test]
    fn other_urls_pass_through() {
        assert!(parse("https://api.example.com/desktop/turnstile.html").is_none());
        assert!(parse("https://challenges.cloudflare.com/desktop/turnstile-done#t=x").is_none());
        assert!(parse("http://api.example.com/desktop/turnstile-done#t=x").is_none());
    }
}
