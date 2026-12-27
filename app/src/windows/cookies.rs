//! L44 Cookie access for the sign-in captures (`sign_in::keep_login`, `twitch::adopt` and
//! `connect`, 7TV's clean-up; L120 V113-14's session checks and wipes), answered in the DevTools Protocol's shape so their parsing stays
//! one thing. On Windows it is the protocol call as before; elsewhere (WebKitGTK has no
//! protocol) it is WebKit's own cookie manager of the window's profile.
//! L52 Not wry's cookie API there: the cookie crate drops a domain cookie's leading dot, so
//! `.twitch.tv` came back bare and went in as a cookie for `twitch.tv` alone. WebKit's jar keeps
//! the dot both ways, so a login is written once, as it was read. 7TV's clean-up off Windows
//! removes WebKit's website-data records instead (`seventv::clean`).

#[cfg(any(not(windows), test))]
use serde_json::{Value, json};
use tauri::WebviewWindow;

#[cfg(any(not(windows), test))]
use crate::sys::webview::{JarCookie, SameSite};
#[cfg(test)]
use crate::sys::webview::merge;

/// L52 What `all` reads off Windows: WebKit answers per address, and these are the Twitch pages
/// whose cookies a login is made of. Every `.twitch.tv` cookie shows on the first one.
#[cfg(not(windows))]
const TWITCH_PAGES: [&str; 7] = [
    "https://www.twitch.tv/",
    "https://twitch.tv/",
    "https://id.twitch.tv/",
    "https://auth.twitch.tv/",
    "https://passport.twitch.tv/",
    "https://m.twitch.tv/",
    "https://gql.twitch.tv/",
];

/// `Network.getAllCookies`' answer: every cookie in the window's profile (off Windows: every
/// cookie Twitch's pages get, all a login capture needs). L120 `also`: the login's own page
/// (`twitch::Site`), read too off Windows (the Twitch login mock's in a mocks build).
pub async fn all(w: &WebviewWindow, also: &str) -> Option<String> {
    #[cfg(windows)]
    {
        let _ = also;
        crate::sys::devtools::call(w, "Network.getAllCookies", "{}".to_owned()).await
    }
    #[cfg(not(windows))]
    {
        let mut urls: Vec<String> = TWITCH_PAGES.iter().map(|u| (*u).to_owned()).collect();
        if !urls.iter().any(|u| u == also) {
            urls.push(also.to_owned());
        }
        crate::sys::webview::cookies(w, urls).await.map(|c| to_cdp(&c))
    }
}

/// L120 Every cookie of the window's profile goes, awaited (`Network.clearBrowserCookies`;
/// off Windows WebKit's website data manager of the profile). `true` when it went through.
pub async fn clear(w: &WebviewWindow) -> bool {
    #[cfg(windows)]
    {
        crate::sys::devtools::call(w, "Network.clearBrowserCookies", "{}".to_owned()).await.is_some()
    }
    #[cfg(not(windows))]
    {
        crate::sys::webview::clear_cookies(w).await
    }
}

/// `Storage.getCookies`' answer: the browser context's cookies.
#[cfg(windows)]
pub async fn stored(w: &WebviewWindow) -> Option<String> {
    crate::sys::devtools::call(w, "Storage.getCookies", "{}".to_owned()).await
}

/// `Network.getCookies`' answer for `url`.
pub async fn for_url(w: &WebviewWindow, url: &str) -> Option<String> {
    #[cfg(windows)]
    {
        let params = serde_json::json!({ "urls": [url] }).to_string();
        crate::sys::devtools::call(w, "Network.getCookies", params).await
    }
    #[cfg(not(windows))]
    {
        crate::sys::webview::cookies(w, vec![url.to_owned()]).await.map(|c| to_cdp(&c))
    }
}

/// `Network.setCookies` with `params` (`{"cookies":[…]}`). `true` when it went through.
pub async fn set(w: &WebviewWindow, params: String) -> bool {
    #[cfg(windows)]
    {
        crate::sys::devtools::call(w, "Network.setCookies", params).await.is_some()
    }
    #[cfg(not(windows))]
    {
        let list = from_cdp(&params);
        !list.is_empty() && crate::sys::webview::add_cookies(w, list).await
    }
}

/// `Network.deleteCookies` for one cookie.
#[cfg(windows)]
pub async fn delete(w: &WebviewWindow, name: String, domain: String, path: String) {
    let params = serde_json::json!({ "name": name, "domain": domain, "path": path }).to_string();
    let _ = crate::sys::devtools::call(w, "Network.deleteCookies", params).await;
}

/// Cookies as `{"cookies":[{name, value, domain, path, secure, httpOnly, session, expires, sameSite}]}`.
#[cfg(any(not(windows), test))]
pub(super) fn to_cdp(cookies: &[JarCookie]) -> String {
    let list: Vec<Value> = cookies
        .iter()
        .map(|c| {
            json!({
                "name": c.name,
                "value": c.value,
                "domain": c.domain,
                "path": c.path,
                "secure": c.secure,
                "httpOnly": c.http_only,
                "session": c.expires.is_none(),
                "expires": c.expires.unwrap_or(-1),
                "sameSite": match c.same_site {
                    SameSite::Strict => "Strict",
                    SameSite::None => "None",
                    SameSite::Lax => "Lax",
                },
            })
        })
        .collect();
    json!({ "cookies": list }).to_string()
}

/// The cookies of `Network.setCookies`' params, the domain as given (a dot stays). One without
/// a name, value or domain is left out.
#[cfg(any(not(windows), test))]
pub(super) fn from_cdp(params: &str) -> Vec<JarCookie> {
    let Ok(v) = serde_json::from_str::<Value>(params) else { return Vec::new() };
    let Some(list) = v.get("cookies").and_then(Value::as_array) else { return Vec::new() };
    list.iter()
        .filter_map(|c| {
            let text = |k: &str| c.get(k).and_then(Value::as_str).map(str::to_owned);
            let flag = |k: &str| c.get(k).and_then(Value::as_bool).unwrap_or(false);
            let domain = text("domain").filter(|d| !d.trim_start_matches('.').is_empty())?;
            Some(JarCookie {
                name: text("name")?,
                value: text("value")?,
                domain,
                path: text("path").unwrap_or_else(|| "/".to_owned()),
                secure: flag("secure"),
                http_only: flag("httpOnly"),
                expires: c.get("expires").and_then(Value::as_f64).filter(|t| *t > 0.0).map(|t| t as i64),
                same_site: match text("sameSite").as_deref() {
                    Some("Strict") => SameSite::Strict,
                    Some("None") => SameSite::None,
                    _ => SameSite::Lax,
                },
            })
        })
        .collect()
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(crate) fn jar(name: &str, value: &str, domain: &str) -> JarCookie {
        JarCookie {
            name: name.into(),
            value: value.into(),
            domain: domain.into(),
            path: "/".into(),
            secure: true,
            http_only: true,
            expires: Some(1_893_456_000),
            same_site: SameSite::None,
        }
    }

    #[test]
    fn cookies_go_through_the_protocol_shape_and_back() {
        let params = json!({ "cookies": [
            { "name": "auth-token", "value": "abc", "domain": ".twitch.tv", "path": "/", "secure": true,
              "httpOnly": true, "sameSite": "None", "expires": 1893456000.0 },
            { "name": "seen", "value": "1", "domain": "www.twitch.tv", "path": "/x", "session": true },
            { "name": "no-domain", "value": "1" },
        ] })
        .to_string();
        let cookies = from_cdp(&params);
        // L52 Written once each, the domain cookie with its dot; one without a domain is dropped.
        assert_eq!(cookies.len(), 2);
        assert_eq!(cookies[0], jar("auth-token", "abc", ".twitch.tv"));
        assert_eq!((cookies[1].domain.as_str(), cookies[1].path.as_str(), cookies[1].expires), ("www.twitch.tv", "/x", None));
        assert_eq!(cookies[1].same_site, SameSite::Lax);
        let back: Value = serde_json::from_str(&to_cdp(&cookies)).unwrap();
        let first = &back["cookies"][0];
        assert_eq!((first["name"].as_str(), first["domain"].as_str(), first["session"].as_bool()), (Some("auth-token"), Some(".twitch.tv"), Some(false)));
        assert_eq!(first["expires"].as_i64(), Some(1_893_456_000));
        assert_eq!(first["sameSite"].as_str(), Some("None"));
        assert_eq!(back["cookies"][1]["session"].as_bool(), Some(true));
        assert_eq!(back["cookies"][1]["expires"].as_i64(), Some(-1));
        assert!(from_cdp("nope").is_empty());
    }

    #[test]
    fn l52_answers_for_several_pages_hold_each_cookie_once() {
        let a = vec![jar("auth-token", "t", ".twitch.tv"), jar("seen", "1", "www.twitch.tv")];
        let b = vec![jar("auth-token", "t", ".twitch.tv"), jar("id", "2", "id.twitch.tv")];
        let merged = merge(vec![a, b]);
        let names: Vec<_> = merged.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["auth-token", "seen", "id"]);
        // Same name, other domain: two cookies.
        assert_eq!(merge(vec![vec![jar("x", "1", ".twitch.tv"), jar("x", "1", "twitch.tv")]]).len(), 2);
    }
}
