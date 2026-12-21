//! V108-02/03 Where a sign-in page opens: the browser used last (else the default one), or
//! a fresh, signed-out app window. Only Twitch's sign-in page and its code page open here.
//! V113-11 An app window for an account that's already here uses that account's Twitch
//! profile, so it's signed in to Twitch once per account (`windows::sign_in`).

use serde::Deserialize;
use tauri::AppHandle;
use ts_rs::TS;
use url::Url;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Place {
    #[default]
    Browser,
    /// A sign-in window: the account's own Twitch profile when it's already here (V113-11),
    /// else a new signed-out one, so another account can sign in.
    App,
}

/// A sign-in page and where it opens. `account`: the account the sign-in is for, if known.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub place: Place,
    pub url: String,
    pub account: Option<String>,
}

impl Page {
    pub fn new(place: Place, url: &str, account: Option<&str>) -> Self {
        Self {
            place,
            url: url.to_owned(),
            account: account.map(str::to_owned),
        }
    }
}

/// Twitch's sign-in page for this app, or twitch.tv/activate (with the code filled in).
pub fn allowed(url: &str) -> bool {
    cyex_auth::browser::is_authorize_url(url) || is_activation(url)
}

pub fn is_activation(url: &str) -> bool {
    Url::parse(url).is_ok_and(|u| {
        u.scheme() == "https"
            && matches!(u.host_str(), Some("www.twitch.tv" | "twitch.tv"))
            && u.port().is_none()
            && u.path().trim_end_matches('/') == "/activate"
    })
}

/// L59 L64 Where a sign-in really opens: with no browser on the system (WSL, a bare install) it's
/// the app's window, and then it is one in full (the login is kept for the account, V113-11).
pub fn effective(place: Place) -> Place {
    if place == Place::Browser && !crate::sys::browsers::has_browser() {
        Place::App
    } else {
        place
    }
}

/// V113-13 How often one sign-in sends the activate page back for its code.
pub const MAX_AGAIN: u8 = 2;

fn device_code(url: &Url) -> Option<String> {
    url.query_pairs().find(|(k, v)| k == "device-code" && !v.trim().is_empty()).map(|(_, v)| v.into_owned())
}

/// V113-13 `landed` is the activate page without a code while `stored` (the sign-in's own page)
/// is the activate page with one: Twitch's login redirect dropped it. Nothing else qualifies.
pub fn needs_code_again(landed: &str, stored: &str) -> bool {
    let (Ok(l), Ok(s)) = (Url::parse(landed), Url::parse(stored)) else {
        return false;
    };
    is_activation(landed) && is_activation(stored) && device_code(&l).is_none() && device_code(&s).is_some()
}

pub fn open(app: &AppHandle, page: &Page) -> Result<(), String> {
    let url = page.url.as_str();
    if !allowed(url) {
        return Err("That isn’t Twitch’s sign-in page.".into());
    }
    match page.place {
        Place::App => crate::windows::sign_in::open(app, url, page.account.as_deref()),
        Place::Browser => {
            if crate::sys::browsers::open_in_last_browser(url) {
                return Ok(());
            }
            crate::sys::browsers::open_url(app, url)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_twitch_sign_in_pages() {
        assert!(allowed("https://www.twitch.tv/activate?device-code=ABCDEFGH"));
        assert!(allowed("https://twitch.tv/activate/"));
        assert!(allowed(&cyex_auth::browser::authorize_url("abc", "s", "n")));
        assert!(!allowed("http://www.twitch.tv/activate?device-code=A"));
        assert!(!allowed("https://www.twitch.tv/settings"));
        assert!(!allowed("https://www.twitch.tv:444/activate"));
        assert!(!allowed("https://twitch.tv.evil.example/activate"));
        assert!(!allowed("https://evil.example/activate"));
        assert!(!allowed("file:///C:/Windows/notepad.exe"));
    }

    #[test]
    fn the_code_is_asked_for_again_only_on_a_bare_activate_page() {
        let stored = "https://www.twitch.tv/activate?device-code=ABCDEFGH";
        assert!(needs_code_again("https://www.twitch.tv/activate", stored));
        assert!(needs_code_again("https://www.twitch.tv/activate/?foo=1", stored));
        assert!(needs_code_again("https://www.twitch.tv/activate?device-code=", stored));
        assert!(!needs_code_again(stored, stored));
        assert!(!needs_code_again("https://www.twitch.tv/login", stored));
        assert!(!needs_code_again("https://www.twitch.tv/", stored));
        assert!(!needs_code_again("https://evil.example/activate", stored));
        assert!(!needs_code_again("https://www.twitch.tv/activate", "https://www.twitch.tv/activate"));
        assert!(!needs_code_again("https://www.twitch.tv/activate", "https://id.twitch.tv/oauth2/authorize?x=1"));
        assert!(!needs_code_again("nonsense", stored));
    }
}
