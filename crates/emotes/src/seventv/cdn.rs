//! V116-16 Where 7TV pictures (emotes, badges, paint layers, profile pictures) are loaded
//! from: 7TV's own CDN or a byte-identical mirror the user picked. The only place in Rust that
//! names these hosts; the UI has its twin in `ui/src/lib/sevenTvCdn.ts`, and both are checked
//! against `tests/fixtures/7tv/cdn_vectors.json`. Data keeps 7TV's URLs; a host is applied only
//! when a picture is fetched. The 7TV API and EventAPI hosts are not affected.

/// 7TV's CDN: what the API gives and what ids are built into.
pub const ORIGIN: &str = "https://cdn.7tv.app/";

/// The picture hosts on offer (`chat.seventvCdn`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cdn {
    #[default]
    SevenTv,
    /// cdn.lilb.dev: a caching mirror of cdn.7tv.app (same paths, same bytes; research 2026/12/17).
    Lilb,
}

impl Cdn {
    /// `https://<host>/`.
    pub const fn base(self) -> &'static str {
        match self {
            Self::SevenTv => ORIGIN,
            Self::Lilb => "https://cdn.lilb.dev/",
        }
    }
}

/// The URL to load for a 7TV picture `url` from `cdn`. Anything not exactly on 7TV's CDN over
/// https (another provider, a lookalike host, a user part) comes back unchanged.
pub fn url(cdn: Cdn, url: &str) -> String {
    match url.strip_prefix(ORIGIN) {
        Some(path) if cdn != Cdn::SevenTv => format!("{}{path}", cdn.base()),
        _ => url.to_owned(),
    }
}

/// An emote's file (`2x.webp`) on 7TV's CDN.
pub fn emote(id: &str, file: &str) -> String {
    format!("{ORIGIN}emote/{id}/{file}")
}

/// 7TV's own URL for a picture loaded from any offered host.
pub fn canonical(url: &str) -> String {
    match url.strip_prefix(Cdn::Lilb.base()) {
        Some(path) => format!("{ORIGIN}{path}"),
        None => url.to_owned(),
    }
}

/// What to try for one fetch: the chosen host, then 7TV's when that is another one.
pub fn tries(cdn: Cdn, canonical: &str) -> Vec<String> {
    let first = url(cdn, canonical);
    if first == canonical { vec![first] } else { vec![first, canonical.to_owned()] }
}

/// Only 7TV's CDN, and nothing that could close a CSS string (paint layers).
pub fn safe_css_url(u: &str) -> bool {
    u.starts_with(ORIGIN) && !u.contains(['"', '\\', '(', ')', ';', '<', '>', '\n'])
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn vectors() -> Value {
        let path = format!("{}/tests/fixtures/7tv/cdn_vectors.json", env!("CARGO_MANIFEST_DIR"));
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    /// T1 Every row, every host, both ways.
    #[test]
    fn the_shared_vectors_hold() {
        let v = vectors();
        assert_eq!(v["hosts"]["sevenTv"], "cdn.7tv.app");
        assert_eq!(v["hosts"]["lilb"], "cdn.lilb.dev");
        let rows = v["rows"].as_array().unwrap();
        assert!(rows.len() >= 10);
        for r in rows {
            let input = r["in"].as_str().unwrap();
            for (key, cdn) in [("sevenTv", Cdn::SevenTv), ("lilb", Cdn::Lilb)] {
                let want = r[key].as_str().unwrap();
                assert_eq!(url(cdn, input), want, "{} on {key}", r["kind"]);
                assert_eq!(canonical(want), r["canonical"].as_str().unwrap(), "{} back from {key}", r["kind"]);
            }
        }
    }

    #[test]
    fn hosts_match_the_vector_file() {
        let v = vectors();
        for (key, cdn) in [("sevenTv", Cdn::SevenTv), ("lilb", Cdn::Lilb)] {
            assert_eq!(cdn.base(), format!("https://{}/", v["hosts"][key].as_str().unwrap()));
        }
    }

    /// T10 A mirror fetch falls back to 7TV once; 7TV alone has nothing to fall back to.
    #[test]
    fn tries_list_the_mirror_then_the_origin() {
        let c = emote("01FG70GMPR00021TQRJX35KWP1", "2x.webp");
        assert_eq!(c, "https://cdn.7tv.app/emote/01FG70GMPR00021TQRJX35KWP1/2x.webp");
        assert_eq!(tries(Cdn::SevenTv, &c), std::slice::from_ref(&c));
        assert_eq!(tries(Cdn::Lilb, &c), ["https://cdn.lilb.dev/emote/01FG70GMPR00021TQRJX35KWP1/2x.webp".to_owned(), c.clone()]);
        assert_eq!(tries(Cdn::Lilb, "https://cdn.betterttv.net/emote/x/2x.webp").len(), 1);
    }

    #[test]
    fn css_urls_stay_on_7tv() {
        assert!(safe_css_url("https://cdn.7tv.app/paint/a/layer/b/1x.webp"));
        assert!(!safe_css_url("https://cdn.lilb.dev/paint/a/layer/b/1x.webp"));
        assert!(!safe_css_url("https://cdn.7tv.app/a\")x"));
    }
}
