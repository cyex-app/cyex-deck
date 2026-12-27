//! V117-25 Twitch's ID token (OpenID Connect): a signed note from Twitch that says which Twitch
//! user signed in. cyex cosmetics send api.cyex.app this, never a Twitch token. The app only reads
//! its payload (whose it is, which nonce); the server checks Twitch's signature.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::Deserialize;

/// Longest ID token taken (Twitch's are about 800 characters).
pub const MAX_LEN: usize = 4096;

/// A fresh `nonce` for one authorize request: 32 bytes from the OS, base64url (43 printable
/// characters; the server takes 16 to 128).
pub fn new_nonce() -> String {
    let mut buf = [0u8; 32];
    if getrandom::fill(&mut buf).is_ok() {
        return URL_SAFE_NO_PAD.encode(buf);
    }
    // No OS randomness: two `new_state`s, still 64 unguessable hex characters.
    format!("{}{}", crate::browser::new_state(), crate::browser::new_state())
}

/// Three non-empty base64url parts, at most `MAX_LEN` long.
pub fn shape_ok(jwt: &str) -> bool {
    let parts: Vec<&str> = jwt.split('.').collect();
    jwt.len() <= MAX_LEN
        && parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
}

/// What the app reads from an ID token's payload.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Claims {
    /// The Twitch user ID.
    pub sub: String,
    pub nonce: String,
    /// When it runs out (unix seconds, 0: not said).
    pub exp: i64,
}

/// The payload, unverified. `None` for anything that isn't an ID token's shape.
pub fn claims(jwt: &str) -> Option<Claims> {
    if !shape_ok(jwt) {
        return None;
    }
    let payload = jwt.split('.').nth(1)?;
    let bytes = URL_SAFE_NO_PAD.decode(payload).ok()?;
    let c: Claims = serde_json::from_slice(&bytes).ok()?;
    let id_ok = (1..=20).contains(&c.sub.len()) && c.sub.bytes().all(|b| b.is_ascii_digit());
    id_ok.then_some(c)
}

/// V119-26 Whether it can still be sent at `now` (unix seconds): half a minute left at least.
pub fn still_valid(jwt: &str, now: i64) -> bool {
    claims(jwt).is_some_and(|c| c.exp > now + 30)
}

/// Why an ID token isn't the one asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mismatch {
    /// Not an ID token.
    Malformed,
    /// Made for another request.
    Nonce,
    /// Another Twitch user's.
    OtherUser,
}

/// The ID token answers our request (`nonce`) and is `user_id`'s.
pub fn check(jwt: &str, nonce: &str, user_id: &str) -> Result<(), Mismatch> {
    let c = claims(jwt).ok_or(Mismatch::Malformed)?;
    if nonce.is_empty() || c.nonce != nonce {
        return Err(Mismatch::Nonce);
    }
    if c.sub != user_id {
        return Err(Mismatch::OtherUser);
    }
    Ok(())
}

/// An unsigned ID token for `sub` (`alg: none`): the mocks' stand-in only. api.cyex.app
/// refuses it, as it checks Twitch's signature.
pub fn unsigned(sub: &str, nonce: &str, aud: &str) -> String {
    let part = |v: serde_json::Value| URL_SAFE_NO_PAD.encode(v.to_string());
    let head = part(serde_json::json!({ "alg": "none", "typ": "JWT" }));
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let body = part(serde_json::json!({ "sub": sub, "nonce": nonce, "aud": aud, "exp": now + 900 }));
    format!("{head}.{body}.mock")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jwt(payload: &str) -> String {
        format!(
            "{}.{}.c2ln",
            URL_SAFE_NO_PAD.encode(br#"{"alg":"RS256"}"#),
            URL_SAFE_NO_PAD.encode(payload)
        )
    }

    #[test]
    fn nonces_are_fresh_printable_and_in_range() {
        let (a, b) = (new_nonce(), new_nonce());
        assert_ne!(a, b);
        assert!((16..=128).contains(&a.len()), "{}", a.len());
        assert!(a.bytes().all(|c| c.is_ascii_graphic()));
    }

    #[test]
    fn reads_sub_and_nonce() {
        let t = jwt(r#"{"sub":"1294600497","nonce":"n0nce-abcdefghijk","aud":"x","iss":"https://id.twitch.tv/oauth2"}"#);
        assert!(shape_ok(&t));
        assert_eq!(
            claims(&t),
            Some(Claims {
                sub: "1294600497".into(),
                nonce: "n0nce-abcdefghijk".into(),
                exp: 0,
            })
        );
        assert_eq!(check(&t, "n0nce-abcdefghijk", "1294600497"), Ok(()));
        assert_eq!(check(&t, "other", "1294600497"), Err(Mismatch::Nonce));
        assert_eq!(check(&t, "", "1294600497"), Err(Mismatch::Nonce));
        assert_eq!(check(&t, "n0nce-abcdefghijk", "42"), Err(Mismatch::OtherUser));
    }

    #[test]
    fn the_unsigned_stand_in_reads_like_twitchs() {
        let t = unsigned("42", "n0nce-n0nce-n0nce", "client");
        assert_eq!(check(&t, "n0nce-n0nce-n0nce", "42"), Ok(()));
    }

    #[test]
    fn malformed_input_reads_as_nothing() {
        for bad in [
            "",
            "a.b",
            "a.b.c.d",
            "a..c",
            "a.b.",
            "a.b c.d",
            "a.b+c.d",
            "x.%%%.y",
            &jwt("not json"),
            &jwt(r#"{"sub":"12a"}"#),
            &jwt(r#"{"sub":""}"#),
            &jwt(r#"{"sub":123}"#),
            &jwt(r#"{"nonce":"n"}"#),
            &jwt(&format!(r#"{{"sub":"{}"}}"#, "1".repeat(21))),
            &format!("a.{}.c", "b".repeat(MAX_LEN)),
        ] {
            assert_eq!(claims(bad), None, "{bad:.40}");
            assert_eq!(check(bad, "n", "1"), Err(Mismatch::Malformed));
        }
    }

    #[test]
    fn v119_26_a_token_is_sent_again_only_while_it_lasts() {
        let t = jwt(r#"{"sub":"42","nonce":"n0nce","exp":1000}"#);
        assert!(still_valid(&t, 900));
        assert!(!still_valid(&t, 980), "about to run out");
        assert!(!still_valid(&t, 1001));
        assert!(!still_valid(&jwt(r#"{"sub":"42","nonce":"n0nce"}"#), 1), "no end said");
    }
}
