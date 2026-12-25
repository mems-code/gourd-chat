//! 设备专用 sk- 令牌的准备（设计文档 5.1、5.2）

use reqwest::{Client, Method};
use serde::Deserialize;
use serde::de::IgnoredAny;
use serde_json::json;

use crate::auth::{AuthState, session};
use crate::error::{AppError, AppResult};
use crate::secrets::{self, StoredRelayKey};

/// 设备令牌的 new-api 分组。默认空串：new-api 对空分组的令牌用用户自己的分组，
/// 能用哪些模型由用户分组决定。编译期可用 `GOURDCHAT_TOKEN_GROUP` 绑定固定分组。
pub const TOKEN_GROUP: &str = match option_env!("GOURDCHAT_TOKEN_GROUP") {
    Some(g) => g,
    None => "",
};

/// 403 是否因为令牌绑定的分组无权访问或已弃用。这两条消息没有错误码，会按语言翻译，
/// 但一定带分组名；令牌跟随用户分组时不会出现这类错误
pub fn is_group_forbidden(message: &str) -> bool {
    !TOKEN_GROUP.is_empty() && message.contains(TOKEN_GROUP)
}

/// 令牌名 `GourdChat-<8 位>`。取 UUIDv7 末尾 8 位：开头是时间戳，同一分钟内装的两台设备会撞名。
pub fn token_name(device_id: &str) -> String {
    let hex: String = device_id.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    let tail = &hex[hex.len().saturating_sub(8)..];
    format!("GourdChat-{tail}")
}

#[derive(Debug, Deserialize)]
struct TokenItem {
    id: i64,
    name: String,
    #[serde(default)]
    group: String,
}

#[derive(Debug, Deserialize)]
struct TokenPage {
    #[serde(default)]
    items: Option<Vec<TokenItem>>,
}

#[derive(Debug, Deserialize)]
struct KeyData {
    key: String,
}

/// 创建和修正分组时共用的字段
fn token_body(name: &str) -> serde_json::Value {
    json!({
        "name": name,
        "expired_time": -1,
        "remain_quota": 0,
        "unlimited_quota": true,
        "model_limits_enabled": false,
        "model_limits": "",
        "group": TOKEN_GROUP,
    })
}

async fn find(client: &Client, auth: &AuthState, name: &str) -> AppResult<Option<TokenItem>> {
    // 关键词不含 %，new-api 按名称精确匹配
    let path = format!("/api/token/search?keyword={}&p=1&page_size=100", urlencode(name));
    let page: TokenPage = session::api_request(client, auth, Method::GET, &path, None).await?;
    Ok(page.items.unwrap_or_default().into_iter().find(|t| t.name == name))
}

fn urlencode(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

/// 准备设备令牌：钥匙串里有就直接用，否则在服务端查找或创建，取完整 Key 存进钥匙串。
pub async fn prepare(client: &Client, auth: &AuthState, device_id: &str) -> AppResult<StoredRelayKey> {
    // 串行：两个并发调用都查不到令牌时会各建一个
    static PREPARE_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _guard = PREPARE_LOCK.lock().await;
    let (origin, user_id) = session::current(auth).await?;
    // 分组和当前设置一致才直接用；旧版本存的 Key 没有分组字段，要去服务端改一次分组
    if let Some(k) = secrets::load_relay_key(&origin, user_id)?.filter(|k| k.group.as_deref() == Some(TOKEN_GROUP)) {
        return Ok(k);
    }
    let name = token_name(device_id);
    let item = match find(client, auth, &name).await? {
        Some(item) => item,
        None => {
            let _: IgnoredAny = session::api_request(client, auth, Method::POST, "/api/token/", Some(&token_body(&name))).await?;
            find(client, auth, &name)
                .await?
                .ok_or_else(|| AppError::Internal("令牌创建后没有找到".into()))?
        }
    };
    if item.group != TOKEN_GROUP {
        let mut body = token_body(&name);
        body["id"] = json!(item.id);
        let _: IgnoredAny = session::api_request(client, auth, Method::PUT, "/api/token/", Some(&body)).await?;
    }
    let key: KeyData =
        session::api_request(client, auth, Method::POST, &format!("/api/token/{}/key", item.id), None).await?;
    let key = if key.key.starts_with("sk-") { key.key } else { format!("sk-{}", key.key) };
    let stored = StoredRelayKey { token_id: item.id, name, key, group: Some(TOKEN_GROUP.to_owned()) };
    secrets::save_relay_key(&origin, user_id, &stored)?;
    Ok(stored)
}

/// 中转接口返回 401 时调用：丢掉本地 Key，下次 prepare 重新从服务端取
pub async fn invalidate(auth: &AuthState) -> AppResult<()> {
    let (origin, user_id) = session::current(auth).await?;
    secrets::delete_relay_key(&origin, user_id)
}

#[cfg(test)]
mod tests {
    use super::token_name;

    #[test]
    fn name_uses_random_tail() {
        assert_eq!(token_name("01936f3a-7b2c-7d4e-8f90-1a2b3c4d5e6f"), "GourdChat-3c4d5e6f");
        assert!(token_name("01936f3a-7b2c-7d4e-8f90-1a2b3c4d5e6f").len() <= 50);
    }

    #[test]
    fn old_stored_key_has_no_group() {
        let old: crate::secrets::StoredRelayKey =
            serde_json::from_str(r#"{"token_id":1,"name":"GourdChat-1","key":"sk-x"}"#).unwrap();
        assert_eq!(old.group, None);
    }
}
