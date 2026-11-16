//! L44 Cookie access for the sign-in captures (`sign_in::keep_login`, `twitch::adopt` and
//! `connect`, 7TV's clean-up), answered in the DevTools Protocol's shape so their parsing stays
//! one thing. On Windows it is the protocol call as before; elsewhere (WebKitGTK has no
//! protocol) it is tauri's cookie store of the window's own profile.

use serde_json::{Value, json};
use tauri::WebviewWindow;
use tauri::webview::cookie::time::OffsetDateTime;
use tauri::webview::cookie::{Cookie, Expiration, SameSite};

/// `Network.getAllCookies`' answer: every cookie in the window's profile.
pub async fn all(w: &WebviewWindow) -> Option<String> {
    if cfg!(windows) {
        return crate::sys::devtools::call(w, "Network.getAllCookies", "{}".to_owned()).await;
    }
    let w = w.clone();
    let found = tauri::async_runtime::spawn_blocking(move || w.cookies()).await.ok()?.ok()?;
    Some(to_cdp(&found))
}

/// `Storage.getCookies`' answer: the browser context's cookies (the same set as `all`
/// elsewhere).
pub async fn stored(w: &WebviewWindow) -> Option<String> {
    if cfg!(windows) {
        return crate::sys::devtools::call(w, "Storage.getCookies", "{}".to_owned()).await;
    }
    all(w).await
}

/// `Network.getCookies`' answer for `url`.
pub async fn for_url(w: &WebviewWindow, url: &str) -> Option<String> {
    if cfg!(windows) {
        let params = json!({ "urls": [url] }).to_string();
        return crate::sys::devtools::call(w, "Network.getCookies", params).await;
    }
    let (w, url) = (w.clone(), url.parse().ok()?);
    let found = tauri::async_runtime::spawn_blocking(move || w.cookies_for_url(url)).await.ok()?.ok()?;
    Some(to_cdp(&found))
}

/// `Network.setCookies` with `params` (`{"cookies":[…]}`). `true` when it went through.
pub async fn set(w: &WebviewWindow, params: String) -> bool {
    if cfg!(windows) {
        return crate::sys::devtools::call(w, "Network.setCookies", params).await.is_some();
    }
    let w = w.clone();
    tauri::async_runtime::spawn_blocking(move || from_cdp(&params).into_iter().all(|c| w.set_cookie(c).is_ok()))
        .await
        .unwrap_or(false)
}

/// `Network.deleteCookies` for one cookie.
pub async fn delete(w: &WebviewWindow, name: String, domain: String, path: String) {
    if cfg!(windows) {
        let params = json!({ "name": name, "domain": domain, "path": path }).to_string();
        let _ = crate::sys::devtools::call(w, "Network.deleteCookies", params).await;
        return;
    }
    let w = w.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        let cookie = Cookie::build((name, String::new())).domain(domain).path(path).build();
        w.delete_cookie(cookie)
    })
    .await;
}

/// Cookies as `{"cookies":[{name, value, domain, path, secure, httpOnly, session, expires, sameSite}]}`.
fn to_cdp(cookies: &[Cookie<'_>]) -> String {
    let list: Vec<Value> = cookies
        .iter()
        .map(|c| {
            let at = match c.expires() {
                Some(Expiration::DateTime(t)) => Some(t.unix_timestamp()),
                _ => None,
            };
            let same_site = match c.same_site() {
                Some(SameSite::Strict) => "Strict",
                Some(SameSite::None) => "None",
                _ => "Lax",
            };
            json!({
                "name": c.name(),
                "value": c.value(),
                "domain": c.domain().unwrap_or_default(),
                "path": c.path().unwrap_or("/"),
                "secure": c.secure().unwrap_or(false),
                "httpOnly": c.http_only().unwrap_or(false),
                "session": at.is_none(),
                "expires": at.unwrap_or(-1),
                "sameSite": same_site,
            })
        })
        .collect();
    json!({ "cookies": list }).to_string()
}

/// The cookies of `Network.setCookies`' params.
fn from_cdp(params: &str) -> Vec<Cookie<'static>> {
    let Ok(v) = serde_json::from_str::<Value>(params) else { return Vec::new() };
    let Some(list) = v.get("cookies").and_then(Value::as_array) else { return Vec::new() };
    list.iter()
        .filter_map(|c| {
            let text = |k: &str| c.get(k).and_then(Value::as_str).map(str::to_owned);
            let flag = |k: &str| c.get(k).and_then(Value::as_bool).unwrap_or(false);
            let mut b = Cookie::build((text("name")?, text("value")?)).secure(flag("secure")).http_only(flag("httpOnly"));
            b = b.path(text("path").unwrap_or_else(|| "/".to_owned()));
            b = b.same_site(match text("sameSite").as_deref() {
                Some("Strict") => SameSite::Strict,
                Some("None") => SameSite::None,
                _ => SameSite::Lax,
            });
            let at = c.get("expires").and_then(Value::as_f64).filter(|t| *t > 0.0);
            if let Some(t) = at.and_then(|t| OffsetDateTime::from_unix_timestamp(t as i64).ok()) {
                b = b.expires(Expiration::DateTime(t));
            }
            let cookie = b.build();
            Some(hosts(text("domain").unwrap_or_default().as_str()).into_iter().map(move |h| {
                let mut c = cookie.clone();
                c.set_domain(h);
                c
            }))
        })
        .flatten()
        .collect()
}

/// Hosts a cookie of `domain` is written for. The cookie crate (and so wry's `set_cookie`)
/// drops the leading dot, and WebKit then keeps the cookie for that exact host only; a
/// `.twitch.tv` login would never reach `www.twitch.tv`. So a domain cookie becomes one cookie
/// per host the app's pages use.
fn hosts(domain: &str) -> Vec<String> {
    let Some(bare) = domain.strip_prefix('.') else { return vec![domain.to_owned()] };
    ["", "www.", "id.", "passport.", "m.", "dashboard."].iter().map(|p| format!("{p}{bare}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookies_go_through_the_protocol_shape_and_back() {
        let jar = json!({ "cookies": [
            { "name": "auth-token", "value": "abc", "domain": ".twitch.tv", "path": "/", "secure": true,
              "httpOnly": true, "sameSite": "None", "expires": 1893456000.0 },
            { "name": "seen", "value": "1", "domain": "www.twitch.tv", "path": "/x", "session": true },
        ] })
        .to_string();
        let cookies = from_cdp(&jar);
        // The domain cookie goes out once per host; the host cookie once.
        assert_eq!(cookies.len(), 7);
        let hosts: Vec<_> = cookies.iter().take(6).filter_map(|c| c.domain()).collect();
        assert_eq!(hosts, ["twitch.tv", "www.twitch.tv", "id.twitch.tv", "passport.twitch.tv", "m.twitch.tv", "dashboard.twitch.tv"]);
        assert_eq!((cookies[0].secure(), cookies[0].http_only()), (Some(true), Some(true)));
        assert!(matches!(cookies[0].expires(), Some(Expiration::DateTime(_))));
        assert_eq!(cookies[6].domain(), Some("www.twitch.tv"));
        assert!(cookies[6].expires().is_none());
        let back: Value = serde_json::from_str(&to_cdp(&cookies)).unwrap();
        let first = &back["cookies"][1];
        assert_eq!((first["name"].as_str(), first["domain"].as_str(), first["session"].as_bool()), (Some("auth-token"), Some("www.twitch.tv"), Some(false)));
        assert_eq!(first["expires"].as_i64(), Some(1_893_456_000));
        assert_eq!(first["sameSite"].as_str(), Some("None"));
        assert_eq!(back["cookies"][6]["session"].as_bool(), Some(true));
    }

    #[test]
    fn a_login_survives_the_capture_filters() {
        let jar = to_cdp(&from_cdp(r#"{"cookies":[{"name":"auth-token","value":"t","domain":".twitch.tv","path":"/"}]}"#));
        assert!(crate::windows::twitch::has_session(&jar) == Some(true));
        assert!(from_cdp("nope").is_empty());
    }
}
