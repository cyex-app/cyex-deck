//! V116-42 What a debug report leaves out: sign-ins, tokens, cookies, client ids and secrets,
//! OAuth codes, emails, IP addresses, the user folder, chat text and full URLs. Names
//! (logins, the PC's user) become short codes that match only within one report. When in
//! doubt a value goes; the report is for finding bugs, not for reading people.

use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;
use std::net::Ipv6Addr;
use std::sync::LazyLock;

use regex::{Captures, Regex};
use serde_json::Value;

fn re(p: &str) -> Regex {
    Regex::new(p).expect("redaction pattern")
}

static HEADER: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i)\b(authorization|proxy-authorization|cookie|set-cookie|client-integrity|x-device-id)\b\s*[:=][^\r\n]*"));
static URL: LazyLock<Regex> = LazyLock::new(|| re(r#"(?i)\b(https?|wss?)://([^/\s"'<>?#\\]+)[^\s"'<>\\]*"#));
static EMAIL: LazyLock<Regex> = LazyLock::new(|| re(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*\.[A-Za-z]{2,}"));
static SECRET_KV: LazyLock<Regex> = LazyLock::new(|| {
    re(r#"(?i)\b(access_token|refresh_token|id_token|auth_token|auth-token|token|client_secret|clientsecret|client_id|clientid|client-id|code|password|passwd|secret|api_key|apikey|sig|signature|webhook)("?\s*[:=]\s*"?)[^"&\s,;}\]]+"#)
});
static BEARER: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(oauth|bearer)(:|\s+)[A-Za-z0-9._~+/=-]+"));
static NAME_KV: LazyLock<Regex> = LazyLock::new(|| {
    re(r#"(?i)\b(login|user|username|user_login|user_name|channel|channel_login|display_name|displayname|account|nick)("?\s*[:=]\s*"?#?)([A-Za-z0-9_]{1,25})\b"#)
});
static IRC: LazyLock<Regex> = LazyLock::new(|| re(r"\b(PRIVMSG|WHISPER|NOTICE|USERNOTICE)\s+#?([A-Za-z0-9_]+)\s*:[^\r\n]*"));
static HOME: LazyLock<Regex> = LazyLock::new(|| {
    re(r#"(?i)\b[A-Z]:(?:\\\\|\\|/)+Users(?:\\\\|\\|/)+[^\\/\s"']+|/home/[^/\s"']+|/Users/[^/\s"']+"#)
});
static IPV4: LazyLock<Regex> =
    LazyLock::new(|| re(r"\b(?:(?:25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)\.){3}(?:25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)\b"));
static IPV6: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)(^|[^0-9a-z_:.])([0-9a-f]{0,4}(?::[0-9a-f]{0,4}){2,7})($|[^0-9a-z_:])"));
/// Twitch tokens are 30 letters and digits; anything this long without a break is hidden.
static RUN: LazyLock<Regex> = LazyLock::new(|| re(r"[A-Za-z0-9_+/=-]{24,}"));

/// One report's redaction: the names to replace and the salt their codes are made with.
pub struct Redactor {
    salt: RandomState,
    /// Lowercase names that are replaced wherever they stand as a word (3+ characters).
    names: Vec<String>,
}

impl Redactor {
    /// `names`: the signed-in accounts' logins, the PC's user name and the like.
    pub fn new(names: impl IntoIterator<Item = String>) -> Self {
        let mut names: Vec<String> = names
            .into_iter()
            .map(|n| n.trim().to_lowercase())
            .filter(|n| n.chars().count() >= 3)
            .collect();
        // Longest first, so a name inside another is never replaced half.
        names.sort_by_key(|n| std::cmp::Reverse(n.len()));
        names.dedup();
        Self { salt: RandomState::new(), names }
    }

    /// A short code for a name: the same name gives the same code in this report only.
    pub fn code(&self, name: &str) -> String {
        format!("#{:06x}", self.salt.hash_one(name.trim().to_lowercase()) & 0xff_ffff)
    }

    /// Text with everything above taken out.
    pub fn text(&self, s: &str) -> String {
        let s = HEADER.replace_all(s, |c: &Captures| format!("{}: [hidden]", &c[1]));
        let s = URL.replace_all(&s, |c: &Captures| {
            let host = c[2].rsplit('@').next().unwrap_or("");
            format!("{}://{}/…", &c[1], host)
        });
        let s = EMAIL.replace_all(&s, "[email]");
        let s = SECRET_KV.replace_all(&s, "$1$2[hidden]");
        let s = BEARER.replace_all(&s, "$1 [hidden]");
        let s = IRC.replace_all(&s, |c: &Captures| format!("{} {} :[message]", &c[1], self.code(&c[2])));
        let s = NAME_KV.replace_all(&s, |c: &Captures| format!("{}{}{}", &c[1], &c[2], self.code(&c[3])));
        let s = HOME.replace_all(&s, "~");
        let mut s = s.into_owned();
        for n in &self.names {
            s = replace_word(&s, n, &self.code(n));
        }
        let s = IPV4.replace_all(&s, "[ip]");
        let s = IPV6.replace_all(&s, |c: &Captures| {
            let ip = &c[2];
            let groups = ip.split(':').filter(|g| !g.is_empty()).count();
            if ip.parse::<Ipv6Addr>().is_ok() && groups >= 2 {
                format!("{}[ip]{}", &c[1], &c[3])
            } else {
                c[0].to_owned()
            }
        });
        RUN.replace_all(&s, "[hidden]").into_owned()
    }

    /// Settings without anything personal: sign-ins gone, lists only counted, names coded,
    /// secrets hidden, the rest of the text through `text`.
    pub fn settings(&self, key: &str, v: &Value) -> Value {
        let k = key.to_ascii_lowercase();
        const HIDE: &[&str] = &["token", "secret", "password", "cookie", "auth", "email", "code", "webhook", "key", "proxy", "phrase", "message", "text", "note"];
        const NAME: &[&str] = &["login", "user", "channel", "name", "account", "nick"];
        match v {
            Value::Object(m) => Value::Object(
                m.iter()
                    .filter(|(k, _)| !k.eq_ignore_ascii_case("accounts"))
                    .map(|(k, v)| (k.clone(), self.settings(k, v)))
                    .collect(),
            ),
            Value::Array(a) => Value::String(format!("[{} items]", a.len())),
            Value::String(s) if s.is_empty() => Value::String(String::new()),
            Value::String(_) if HIDE.iter().any(|h| k.contains(h)) && !k.contains("font") => Value::String("[hidden]".into()),
            Value::String(s) if NAME.iter().any(|h| k.contains(h)) && !k.contains("font") => Value::String(self.code(s)),
            Value::String(s) if s.chars().count() > 64 => Value::String("[text]".into()),
            Value::String(s) => Value::String(self.text(s)),
            other => other.clone(),
        }
    }
}

/// `text` with every whole-word, any-case `word` (lowercase) replaced by `with`.
fn replace_word(text: &str, word: &str, with: &str) -> String {
    let lower = text.to_lowercase();
    // Lowercasing can change lengths outside ASCII: then no safe byte mapping, leave as is.
    if lower.len() != text.len() || word.is_empty() {
        return text.to_owned();
    }
    let is_word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    let mut from = 0;
    while let Some(i) = lower[from..].find(word).map(|i| i + from) {
        let end = i + word.len();
        let before = i == 0 || !is_word(bytes[i - 1]);
        let after = end >= bytes.len() || !is_word(bytes[end]);
        if before && after && text.is_char_boundary(i) && text.is_char_boundary(end) {
            out.push_str(&text[last..i]);
            out.push_str(with);
            last = end;
        }
        from = end;
    }
    out.push_str(&text[last..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const PLANTED: &[&str] = &[
        "abcdefghijklmnopqrstuvwxyz0123",
        "s3cr3tclientsecretvalue99",
        "kimne78kx3ncx6brgo4mv6wki5h1ko",
        "ABCDEF123456",
        "sessioncookievalue",
        "ffffeeee1111",
        "seryx@example.com",
        "203.0.113.7",
        "2001:db8::7334",
        "fe80::1ff:fe23:4567:890a",
        "C:\\Users\\Seryx",
        "/home/yx",
        "realsecretcode",
        "hunter2pass",
        "streamerlogin",
        "mychannel",
        "hello there friend",
        "secretquery",
    ];

    fn sample() -> String {
        [
            "Authorization: OAuth abcdefghijklmnopqrstuvwxyz0123",
            "irc PASS oauth:abcdefghijklmnopqrstuvwxyz0123",
            "header Bearer ABCDEF123456",
            r#"{"access_token":"abcdefghijklmnopqrstuvwxyz0123","refresh_token": "ffffeeee1111"}"#,
            "client_id=kimne78kx3ncx6brgo4mv6wki5h1ko&client_secret=s3cr3tclientsecretvalue99",
            "redirect ?code=realsecretcode&state=x",
            "password=hunter2pass",
            "Cookie: auth-token=sessioncookievalue; persistent=1",
            "Set-Cookie: sessioncookievalue",
            "mail seryx@example.com",
            "from 203.0.113.7 and [2001:db8::7334] and fe80::1ff:fe23:4567:890a",
            r"log C:\Users\Seryx\AppData\Local\cyex-deck\logs and C:\\Users\\Seryx\\x and /home/yx/.config",
            "stall login=streamerlogin buf=0.4",
            r#"{"channel":"mychannel"}"#,
            "@badges= :a!a@a.tmi.twitch.tv PRIVMSG #mychannel :hello there friend",
            "GET https://usher.ttvnw.net/api/channel/hls/streamerlogin.m3u8?sig=secretquery&token=abcdefghijklmnopqrstuvwxyz0123",
            "account Seryx signed in as Streamerlogin",
        ]
        .join("\n")
    }

    #[test]
    fn planted_secrets_are_gone() {
        let r = Redactor::new(["seryx".to_owned(), "streamerlogin".to_owned()]);
        let out = r.text(&sample());
        for p in PLANTED {
            assert!(!out.to_lowercase().contains(&p.to_lowercase()), "{p} left in:\n{out}");
        }
        assert!(out.contains("Authorization: [hidden]"), "{out}");
        assert!(out.contains("[email]"));
        assert!(out.contains("[ip]"));
        assert!(out.contains("https://usher.ttvnw.net/…"), "{out}");
        assert!(out.contains("PRIVMSG #"), "{out}");
        assert!(out.contains(":[message]"));
        assert!(out.contains(r"~\AppData\Local"), "{out}");
    }

    #[test]
    fn names_get_one_code_per_report() {
        let r = Redactor::new(["streamerlogin".to_owned()]);
        let a = r.text("login=streamerlogin");
        let b = r.text("account StreamerLogin");
        let code = r.code("streamerlogin");
        assert_eq!(a, format!("login={code}"));
        assert_eq!(b, format!("account {code}"));
        assert_eq!(code.len(), 7);
        // Another report, another code (salted), so codes can't be looked up.
        let r2 = Redactor::new(Vec::new());
        assert_ne!(r2.code("streamerlogin"), code);
    }

    #[test]
    fn useful_text_stays() {
        let r = Redactor::new(["yx".to_owned(), "seryx".to_owned()]);
        for keep in [
            "cyex deck 0.1.15",
            "WebView2 131.0.2903.112",
            "Windows 10.0.26300",
            "2026/12/19 15:30:12 UTC stall",
            "net twitch-gql status 502 in 812 ms",
            "accent #145aff",
            "at cyex_deck::player::open_live",
            "rate=1.05 margin=0.75 level=1080p60",
        ] {
            assert_eq!(r.text(keep), keep);
        }
    }

    #[test]
    fn settings_lose_everything_personal() {
        let r = Redactor::new(Vec::new());
        let v = json!({
            "chatFontFamily": "Inter",
            "chatFontSize": 15,
            "smoothScroll": true,
            "recentSearches": ["mychannel", "x"],
            "accounts": {"list": [{"login": "streamerlogin"}]},
            "discord": {"enabled": false, "webhookUrl": "https://discord.com/api/webhooks/1/abc"},
            "streamer": {"apps": ["obs64.exe"]},
            "lastChannel": "mychannel",
            "sound": {"device": "C:\\Users\\Seryx\\ding.wav"},
            "updates": {"skip": "0.1.14", "check": true},
        });
        let out = r.settings("general", &v);
        let s = out.to_string();
        for gone in ["mychannel", "streamerlogin", "Seryx", "api/webhooks"] {
            assert!(!s.contains(gone), "{gone} in {s}");
        }
        assert_eq!(out["chatFontFamily"], "Inter");
        assert_eq!(out["chatFontSize"], 15);
        assert_eq!(out["recentSearches"], "[2 items]");
        assert!(out.get("accounts").is_none());
        assert_eq!(out["discord"]["webhookUrl"], "[hidden]");
        assert_eq!(out["updates"]["skip"], "0.1.14");
        assert!(out["lastChannel"].as_str().unwrap().starts_with('#'));
    }

    #[test]
    fn words_only() {
        assert_eq!(replace_word("yx yxa ayx YX_ yx.", "yx", "#1"), "#1 yxa ayx YX_ #1.");
    }
}
