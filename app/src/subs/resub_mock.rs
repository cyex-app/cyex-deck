//! V113-07 Test builds only: `CYEX_RESUB_MOCK` on a test data folder puts a sub anniversary
//! on every channel read (a month count, default 24 with a streak; `gift` for a gifted one;
//! `fail` makes the share fail) and answers the share itself, so it never reaches Twitch.
//! Set but not on a test data folder: no banner, and a share is refused.

use std::time::Duration;

use cyex_twitch::gql::subs::{ChannelSub, Resub};
use tauri::AppHandle;

pub const VAR: &str = "CYEX_RESUB_MOCK";
const TOKEN: &str = "mock-resub-";

/// The variable's value; `Err` when it is set off a test data folder.
fn value(app: &AppHandle) -> Option<Result<String, ()>> {
    let raw = std::env::var(VAR).ok().filter(|v| !v.trim().is_empty())?;
    Some(if crate::paths::webview(app).is_some() { Ok(raw.trim().to_owned()) } else { Err(()) })
}

fn resub(value: &str, login: &str) -> Resub {
    let gift = value == "gift";
    let months = value.parse::<u32>().unwrap_or(24).max(1);
    Resub {
        id: format!("{TOKEN}{login}-{months}"),
        months,
        streak: (!gift).then_some(months.min(12)),
        gift,
    }
}

pub fn patch(app: &AppHandle, mut s: ChannelSub) -> ChannelSub {
    if let Some(Ok(v)) = value(app) {
        s.resub = Some(resub(&v, &s.channel.login));
    }
    s
}

/// `None`: the mock is off, the real share runs.
pub async fn share(app: &AppHandle, token_id: &str, message: &str, streak: bool) -> Option<Result<(), String>> {
    let v = match value(app)? {
        Ok(v) => v,
        Err(()) => return Some(Err("The resub mock runs only on a test data folder.".into())),
    };
    tokio::time::sleep(Duration::from_millis(400)).await;
    if !token_id.starts_with(TOKEN) {
        return Some(Err("The resub mock shares only its own tokens.".into()));
    }
    eprintln!("resub mock: shared {token_id}, streak {streak}, message {message:?}");
    Some(if v == "fail" { Err("Twitch didn’t take that. Try again in a bit.".into()) } else { Ok(()) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_make_the_right_resub() {
        let r = resub("24", "chan");
        assert_eq!((r.months, r.streak, r.gift), (24, Some(12), false));
        assert!(r.id.starts_with(TOKEN));
        let g = resub("gift", "chan");
        assert_eq!((g.months, g.streak, g.gift), (24, None, true));
        assert_eq!(resub("3", "chan").streak, Some(3));
        assert_eq!(resub("0", "chan").months, 1);
    }
}
