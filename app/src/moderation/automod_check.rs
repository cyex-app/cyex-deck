//! V114-15 The creator dashboard's AutoMod test: type a message, ask Twitch whether AutoMod
//! would hold it (Helix Check AutoMod Status, `moderation:read`), with the channel's own
//! settings. Only the broadcaster's own token works; nothing is sent to chat.

use cyex_twitch::helix::automod_check as api;
use tauri::AppHandle;

use super::http;

const READ: &str = "moderation:read";
/// What Twitch takes in one message.
const MAX_CHARS: usize = 500;

/// Why a text can't be checked, before asking Twitch.
pub fn trim(text: &str) -> Result<&str, String> {
    let t = text.trim();
    if t.is_empty() {
        return Err("Type a message to check.".into());
    }
    if t.chars().count() > MAX_CHARS {
        return Err(format!("A message can have up to {MAX_CHARS} characters."));
    }
    Ok(t)
}

/// `true`: AutoMod lets it through. `account`: whose channel (the dashboard's pick); unset,
/// the stream manager's.
pub async fn check(app: &AppHandle, account: Option<&str>, text: &str) -> Result<bool, String> {
    let text = trim(text)?;
    let id = match account {
        Some(a) => a.to_owned(),
        None => crate::streammanager::manager(app).ok_or(crate::needs::NEEDS_HELIX)?.account_id,
    };
    let (token, client_id) = crate::auth::helix_scoped(app, &id, READ).ok_or(crate::needs::NEEDS_HELIX)?;
    let auth = crate::auth::helix_auth(&token, &client_id);
    let verdict = api::check(&http(app), auth, &id, text).await.map_err(|e| match &e {
        cyex_twitch::Error::Api { status, message } => super::codes::helix(*status, message),
        _ => e.to_string(),
    })?;
    verdict.ok_or_else(|| "Twitch gave no answer.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trims_and_limits_the_text() {
        assert_eq!(trim("  hi there "), Ok("hi there"));
        assert!(trim("   ").is_err());
        assert!(trim(&"x".repeat(501)).unwrap_err().contains("500"));
        assert!(trim(&"x".repeat(500)).is_ok());
    }
}
