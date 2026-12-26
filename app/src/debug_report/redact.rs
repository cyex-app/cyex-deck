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
/// V118-107 Names in a window's label (`panel-room_<login>`, `panel-thread_<login>_<id>`): all after
/// the kind is coded, a login may hold `_` itself. And in subs.log (`shop <login>: …`).
static PLACE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(panel-(?:room|modview|modpanel|whispers|roles|rolesmgr|thread|usercard|chatters|rewards)_)([A-Za-z0-9_-]+)"));
static SHOP: LazyLock<Regex> = LazyLock::new(|| re(r"\b(shop )([A-Za-z0-9_]{1,25}):"));
static IRC: LazyLock<Regex> = LazyLock::new(|| re(r"\b(PRIVMSG|WHISPER|NOTICE|USERNOTICE)\s+#?([A-Za-z0-9_]+)\s*:[^\r\n]*"));
static HOME: LazyLock<Regex> = LazyLock::new(|| {
    re(r#"(?i)\b[A-Z]:(?:\\\\|\\|/)+Users(?:\\\\|\\|/)+[^\\/\s"']+|/home/[^/\s"']+|/Users/[^/\s"']+"#)
});
static IPV4: LazyLock<Regex> =
    LazyLock::new(|| re(r"\b(?:(?:25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)\.){3}(?:25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)\b"));
static IPV6: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)(^|[^0-9a-z_:.])([0-9a-f]{0,4}(?::[0-9a-f]{0,4}){2,7})($|[^0-9a-z_:])"));
/// Twitch tokens are 30 letters and digits; anything this long without a break is hidden.
static RUN: LazyLock<Regex> = LazyLock::new(|| re(r"[A-Za-z0-9_+/=-]{24,}"));

/// V117-01 A long run is hidden unless it is a switch name such as `__NV_DISABLE_EXPLICIT_SYNC`
/// (capitals, digits and `_`, with a `_`): the name stays, a value after `=` is judged alone.
fn keep_switch_name(run: &str) -> String {
    let (name, value) = match run.split_once('=') {
        Some((n, v)) => (n, Some(v)),
        None => (run, None),
    };
    let switch = name.contains('_')
        && name.bytes().any(|b| b.is_ascii_uppercase())
        && name.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_');
    match value {
        _ if !switch => "[hidden]".into(),
        None => name.into(),
        Some(v) if RUN.is_match(v) => format!("{name}=[hidden]"),
        Some(v) => format!("{name}={v}"),
    }
}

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
        let s = PLACE.replace_all(&s, |c: &Captures| format!("{}{}", &c[1], self.code(&c[2])));
        let s = SHOP.replace_all(&s, |c: &Captures| format!("{}{}:", &c[1], self.code(&c[2])));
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
        RUN.replace_all(&s, |c: &Captures| keep_switch_name(&c[0])).into_owned()
    }

    /// Settings without anything personal: sign-ins gone, lists only counted, secrets hidden.
    /// Allow-list: a string or object key stays only when it is a known setting word (a field
    /// name or enum value from the bindings), a colour or a number; free text (window titles,
    /// names, paths, map keys like `chat/<login>`) keeps its known words and codes the rest.
    pub fn settings(&self, key: &str, v: &Value) -> Value {
        let k = key.to_ascii_lowercase();
        const HIDE: &[&str] = &["token", "secret", "password", "cookie", "auth", "email", "code", "webhook", "key", "proxy", "phrase", "message", "text", "note"];
        match v {
            // V118-35 A list of people kept as a map (login to user id): counted like a list.
            Value::Object(m) if k == "neverids" => Value::String(format!("[{} items]", m.len())),
            Value::Object(m) => Value::Object(
                m.iter()
                    .filter(|(k, _)| !k.eq_ignore_ascii_case("accounts"))
                    .map(|(k, v)| (self.free(k), self.settings(k, v)))
                    .collect(),
            ),
            Value::Array(a) => Value::String(format!("[{} items]", a.len())),
            Value::String(s) if s.is_empty() => Value::String(String::new()),
            Value::String(_) if HIDE.iter().any(|h| k.contains(h)) && !k.contains("font") => Value::String("[hidden]".into()),
            Value::String(s) if s.chars().count() > 64 => Value::String("[text]".into()),
            // A font family is no one's name, and it matters for rendering bugs.
            Value::String(s) if k.contains("font") => Value::String(self.text(s)),
            // A title or name is never a colour or number: `#abc123` there is a channel.
            Value::String(s) if k == "title" || k == "label" || k.ends_with("name") => Value::String(self.words(s)),
            Value::String(s) => Value::String(self.free(s)),
            other => other.clone(),
        }
    }

    /// A settings string or key: whole known word, colour or number as is; otherwise each
    /// word kept when known, else coded (a leading `#` goes into the code).
    fn free(&self, s: &str) -> String {
        if safe_shape(s) || known(s) { s.to_owned() } else { self.words(s) }
    }

    fn words(&self, s: &str) -> String {
        WORD.replace_all(s, |c: &Captures| {
            let w = c[0].trim_start_matches('#');
            if known(w) || w.bytes().all(|b| b.is_ascii_digit()) { c[0].to_owned() } else { self.code(w) }
        })
        .into_owned()
    }
}

/// Field names and enum values of every settings type (from the TypeScript bindings at build time).
static VOCAB: &[&str] = include!(concat!(env!("OUT_DIR"), "/report_vocab.rs"));
/// Words in the app's own window titles and key names (panels.ts, the mod view's panels).
const UI_WORDS: &[&str] = &[
    "tab", "chat", "user", "roles", "thread", "recording", "mod", "view", "stream", "manager", "whispers", "overlay", "plugin",
    "console", "activity", "automod", "queue", "banned", "users", "blocked", "terms", "mass", "actions", "mods", "in", "poll",
    "prediction", "reward", "requests", "suspicious", "unban", "viewers", "my", "assigned", "cyex", "deck", "ctrl", "shift",
    "alt", "meta", "enter", "escape", "space", "up", "down", "left", "right", "home", "end", "pageup", "pagedown",
    // Pop-out routes (`chat/<id>`, `modpanel/<login>/<id>`) and mod view panel ids.
    "room", "usercard", "modview", "modpanel", "streammanager", "smpanel", "rolesmgr", "chatters", "rewards", "watched",
];
static KNOWN: LazyLock<std::collections::HashSet<String>> =
    LazyLock::new(|| VOCAB.iter().chain(UI_WORDS).map(|w| w.to_lowercase()).collect());
static WORD: LazyLock<Regex> = LazyLock::new(|| re(r"#?[\p{L}\p{N}_]+"));
static SAFE: LazyLock<Regex> =
    LazyLock::new(|| re(r"^(?:#(?:[0-9a-fA-F]{3,4}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})|[0-9][0-9.,:x% +-]{0,23}|F[0-9]{1,2})$"));

fn known(w: &str) -> bool {
    KNOWN.contains(&w.to_lowercase())
}

/// A colour (`#145aff`), a number, size or version (`1920x1080`, `0.1.14`), a function key.
fn safe_shape(s: &str) -> bool {
    SAFE.is_match(s)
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
        "plantedone",
        "plantedtwo",
        "planted_three",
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
            "shop plantedone: read signed out",
            "panel-room_plantedtwo: reload",
            r#"{"win":"panel-modview_plantedone"}"#,
            "panel-whispers_planted_three: process failed",
            "panel-thread_planted_three_0a1b-22: reload",
            "panel-roles_plantedone_mod_: reload",
            "panel-room_Planted_Three_12345678901234567890: reload",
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
            // V117-01 The `--diagnose` switches (hidden in the 0.1.15 reports).
            "  __NV_DISABLE_EXPLICIT_SYNC=1",
            "  WEBKIT_GST_DMABUF_SINK_DISABLED=1",
            "  GST_PLUGIN_FEATURE_RANK=vah264dec:MARGINAL,vah265dec:MARGINAL",
        ] {
            assert_eq!(r.text(keep), keep);
        }
    }

    #[test]
    fn v117_01_a_switch_keeps_its_name_but_not_a_long_value() {
        let r = Redactor::new(Vec::new());
        assert_eq!(r.text("MY_LONG_SWITCH_NAME_FOR_X=abcdefghijklmnopqrstuvwxyz0123"), "MY_LONG_SWITCH_NAME_FOR_X=[hidden]");
        // Mixed case or no `_` is no switch name: still hidden.
        assert_eq!(r.text("Abcdefghijklmnopqrstuvwxyz_0123"), "[hidden]");
        assert_eq!(r.text("ABCDEFGHIJKLMNOPQRSTUVWXYZ0123"), "[hidden]");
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
        // An unknown key is coded too; its value is still hidden by the key's meaning.
        assert!(out["discord"].as_object().unwrap().values().any(|v| v == "[hidden]"), "{s}");
        assert_eq!(out["updates"]["skip"], "0.1.14");
        // V118-35 Whose highlights are ignored: neither the names nor their Twitch ids.
        let h = r.settings("highlights", &json!({"never": ["ann"], "neverIds": {"ann": "123456789"}}));
        assert_eq!(h["neverIds"], "[1 items]", "{h}");
        assert!(!h.to_string().contains("123456789"));
    }

    #[test]
    fn free_text_in_settings_is_coded() {
        let r = Redactor::new(Vec::new());
        let names = ["plantedone", "plantedtwo", "plantedroom", "abc123", "Plantedthree", "plantedgroup", "plantedhost", "PlantedDir", "plantedfour", "Grüßname"];
        let v = json!({
            "panels": {
                "chat/plantedone": {"title": "plantedone chat", "pinned": true, "geometry": {"x": -5, "y": 10, "width": 380, "height": 680, "maximized": false, "scale": 1.5}},
                "modpanel/plantedtwo/mass": {"title": "Mass actions · plantedtwo"},
                "tab/plantedfour": {"title": "plantedfour"},
                "room": {"title": "#abc123"},
                "thread": {"title": "Thread · #plantedroom"},
                "overlay/x": {"title": "Grüßname overlay"},
            },
            "layouts": [{"name": "Plantedthree"}],
            "active": "plantedgroup",
            "accents": {"plantedone": "#ff0000"},
            "obs": {"folder": "D:\\PlantedDir\\clips"},
            "uploader": {"url": "https://plantedhost.example/up", "formField": "file"},
            "theme": "dark",
            "tabBarSide": "top",
            "accent": "#145aff",
            "zoom": 100,
            "chatPosition": "right",
            "skip": "0.1.14",
        });
        let out = r.settings("windows", &v);
        let s = out.to_string();
        for n in names {
            assert!(!s.to_lowercase().contains(&n.to_lowercase()), "{n} in {s}");
        }
        let p = &out["panels"];
        let chat = p.as_object().unwrap().iter().find(|(k, _)| k.starts_with("chat/#")).expect("chat key coded").1;
        assert_eq!(chat["title"], format!("{} chat", r.code("plantedone")));
        assert_eq!(chat["geometry"]["width"], 380);
        assert_eq!(chat["pinned"], true);
        let mass = p.as_object().unwrap().iter().find(|(k, _)| k.starts_with("modpanel/#") && k.ends_with("/mass")).unwrap_or_else(|| panic!("modpanel key in {s}")).1;
        assert_eq!(mass["title"], format!("Mass actions · {}", r.code("plantedtwo")));
        assert_eq!(p["room"]["title"], r.code("abc123"));
        assert_eq!(p["thread"]["title"], format!("Thread · {}", r.code("plantedroom")));
        for (k, want) in [("theme", json!("dark")), ("tabBarSide", json!("top")), ("accent", json!("#145aff")), ("zoom", json!(100)), ("chatPosition", json!("right")), ("skip", json!("0.1.14"))] {
            assert_eq!(out[k], want, "{k}");
        }
        assert_eq!(out["layouts"], "[1 items]");
        assert_eq!(out["uploader"]["formField"], "file");
        assert!(out["accents"].as_object().unwrap().values().all(|v| v == "#ff0000"));
    }

    #[test]
    fn words_only() {
        assert_eq!(replace_word("yx yxa ayx YX_ yx.", "yx", "#1"), "#1 yxa ayx YX_ #1.");
    }
}
