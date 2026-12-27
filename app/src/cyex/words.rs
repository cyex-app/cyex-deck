//! V109-B02 What the cosmetics area says when cyex says no, and what a code gave.

use serde_json::Value;

use super::api::ApiError;

pub const OFFLINE: &str = "Can’t reach cyex right now.";
/// V117-25 Twitch's check was closed or declined.
pub const UNCONFIRMED: &str = "Confirm it’s you on Twitch to use cyex cosmetics.";
/// V119-26 Nothing came up in Twitch's check, twice.
pub const NO_PAGE: &str = "Twitch’s page didn’t open.";
pub const OTHER_USER: &str = "That’s a different Twitch account.";
/// V119-26 Twitch sent the window to a page that doesn't open in it.
pub const ELSEWHERE: &str = "That page doesn’t open in the Twitch window.";
/// V119-26 Nobody confirmed in time.
pub const NO_ANSWER: &str = "Twitch’s check ran out of time.";
/// V119-26 Twitch's answer wasn't one for this request.
pub const BAD_ANSWER: &str = "Twitch’s answer didn’t fit. Try again.";
/// V117-25 The server didn't take Twitch's answer.
pub const REFUSED: &str = "cyex didn’t take Twitch’s answer. Try again.";

/// V119-26 cyex takes no more requests right now (429).
pub fn busy(retry: Option<u64>) -> String {
    let when = match minutes(retry) {
        None => "in a few minutes".to_owned(),
        Some(1) => "in a minute".to_owned(),
        Some(n) => format!("in {n} minutes"),
    };
    format!("Too many sign-ins right now. Try again {when}.")
}

/// The server's wait in whole minutes, rounded up.
pub fn minutes(retry: Option<u64>) -> Option<u32> {
    retry.map(|s| u32::try_from(s.div_ceil(60)).unwrap_or(u32::MAX).max(1))
}

pub fn error(e: &ApiError) -> String {
    let fixed = match e.code() {
        _ if *e == ApiError::Offline => OFFLINE,
        "not_owned" => "You don’t own that badge.",
        "bad_code" => "That code doesn’t work.",
        "expired" => "That code has run out.",
        "used_up" => "That code was used up.",
        "already_redeemed" => "You already used this code.",
        "owned" => "You already have that.",
        "sold_out" => "Sold out.",
        "too_many" => "Too many tries. Wait a minute.",
        "signed_out" | "bad_token" | "used_token" | "wrong_client" => REFUSED,
        "update_app" => "Update cyex deck to use cyex cosmetics.",
        _ => "",
    };
    if !fixed.is_empty() {
        return fixed.to_owned();
    }
    match e {
        ApiError::Said { message, .. } if !message.trim().is_empty() => message.trim().to_owned(),
        _ => "Something went wrong. Try again.".to_owned(),
    }
}

fn badge_name(id: &str) -> &str {
    match id {
        "founder" => "Founder",
        "supporter" => "Prism",
        "custom" | "plus" | "supporter_plus" => "cyex Plus",
        other => other,
    }
}

/// `{ reward }` as a line: a badge, cyex Plus days, or plain text.
pub fn reward(v: &Value) -> String {
    if let Some(s) = v.as_str().filter(|s| !s.trim().is_empty()) {
        return s.chars().take(120).collect();
    }
    let days = v.get("days").and_then(Value::as_u64);
    let badge = v.get("badge").and_then(Value::as_str);
    match (badge, days) {
        (_, Some(1)) => "1 day of cyex Plus added.".to_owned(),
        (_, Some(n)) => format!("{} days of cyex Plus added.", grouped(n)),
        (Some(b), None) => format!("{} badge added.", badge_name(b)),
        _ => "Code redeemed.".to_owned(),
    }
}

/// Numbers with dots (`1.000`).
fn grouped(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn said(code: &str, message: &str) -> ApiError {
        ApiError::Said {
            status: 409,
            code: code.into(),
            message: message.into(),
            retry: None,
        }
    }

    #[test]
    fn errors_read_short() {
        assert_eq!(error(&ApiError::Offline), OFFLINE);
        assert_eq!(error(&said("sold_out", "x")), "Sold out.");
        assert_eq!(error(&said("new_code", "Try later.")), "Try later.");
        assert_eq!(error(&said("new_code", " ")), "Something went wrong. Try again.");
    }

    #[test]
    fn v119_26_busy_says_when() {
        assert_eq!(busy(None), "Too many sign-ins right now. Try again in a few minutes.");
        assert_eq!(busy(Some(20)), "Too many sign-ins right now. Try again in a minute.");
        assert_eq!(busy(Some(721)), "Too many sign-ins right now. Try again in 13 minutes.");
    }

    #[test]
    fn rewards_read_short() {
        assert_eq!(reward(&json!({"badge":"supporter"})), "Prism badge added.");
        assert_eq!(reward(&json!({"kind":"plus","days":30})), "30 days of cyex Plus added.");
        assert_eq!(reward(&json!({"days":1000})), "1.000 days of cyex Plus added.");
        assert_eq!(reward(&json!({"days":1})), "1 day of cyex Plus added.");
        assert_eq!(reward(&json!("Founder #12 is yours.")), "Founder #12 is yours.");
        assert_eq!(reward(&Value::Null), "Code redeemed.");
    }
}
