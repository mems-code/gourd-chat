use reqwest::header::{HeaderMap, SET_COOKIE};

pub const REFRESH_COOKIE: &str = "new_api_refresh";

/// 从响应的 Set-Cookie 里取出刷新令牌。清除 Cookie（空值）时返回 None。
pub fn extract_refresh(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .filter_map(|line| {
            let pair = line.split(';').next()?.trim();
            let (name, value) = pair.split_once('=')?;
            (name.trim() == REFRESH_COOKIE).then(|| value.trim().trim_matches('"').to_owned())
        })
        .rfind(|v| !v.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::header::HeaderValue;

    fn headers(lines: &[&str]) -> HeaderMap {
        let mut h = HeaderMap::new();
        for l in lines {
            h.append(SET_COOKIE, HeaderValue::from_str(l).unwrap());
        }
        h
    }

    #[test]
    fn picks_refresh_cookie() {
        let h = headers(&[
            "new_api_has_session=1; Path=/; Max-Age=100",
            "new_api_refresh=sid.secret; Path=/api/user/auth; HttpOnly; Secure; SameSite=Strict",
        ]);
        assert_eq!(extract_refresh(&h).as_deref(), Some("sid.secret"));
    }

    #[test]
    fn cleared_cookie_is_none() {
        let h = headers(&["new_api_refresh=; Path=/api/user/auth; Max-Age=0"]);
        assert_eq!(extract_refresh(&h), None);
        assert_eq!(extract_refresh(&HeaderMap::new()), None);
    }
}
