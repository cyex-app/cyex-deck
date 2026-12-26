//! A live stream for one player (1.1) with the ad filter (1.2). hls.js asks for the
//! master, then polls one media playlist; each poll fetches the stream's playlist and,
//! during a break, a backup without ads. What the player gets is stitched together, so it
//! plays on across the switches. Without a clean backup the break is cut out: the
//! picture holds until the stream is back.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use cyex_twitch::{Error, Result};
use serde::Serialize;
use tokio::sync::Mutex;
use ts_rs::TS;

use crate::ads;
use crate::backup::{self, Backups};
use crate::fetch::{Fetch, MASTER_LIMIT, Route};
use crate::hls::master::{self, Variant};
use crate::hls::media::{self, Media};
use crate::replay::Shared;
use crate::stitch::Stitcher;

#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// List the segments still being made, like Twitch's low latency mode.
    pub low_latency: bool,
    /// 1.2
    pub block_ads: bool,
}

/// Shown on the player during a break.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum AdState {
    #[default]
    None,
    /// Playing a backup without ads, maybe in lower quality.
    Backup,
    /// No backup without ads: the break is cut out.
    Waiting,
    /// Blocking is off and an ad plays.
    Showing,
}

/// V114-45 How long the variants fetched when the player opened wait for hls.js's first ask;
/// past that, or for any later ask (V114-M31), usher is asked again.
const REUSE: Duration = Duration::from_secs(10);

pub struct Live<F> {
    fetch: F,
    login: String,
    options: Options,
    state: Mutex<State>,
    /// V108-N24 Where what the player got is kept for going back.
    replay: Option<Shared>,
}

struct State {
    /// The stream's variants, best first.
    variants: Option<Vec<Variant>>,
    /// V118-61 The variants as the player's master numbered them. A stream that restarted may come
    /// back with other qualities: its numbers still mean these.
    listed: Vec<Variant>,
    /// V114-45 When `prefetch` loaded `variants`, until a master request used them (V114-M31).
    spare: Option<Instant>,
    /// V116-19 When `prefetch` failed slowly (no answer in time, no connection) and how: the
    /// master request that waited on it gets the same answer instead of asking usher again.
    failed: Option<(Instant, Error)>,
    /// What each variant's player got so far.
    /// V118-61 Sound only and video apart: after a new master a number may be the other kind.
    out: HashMap<(usize, bool), Stitcher>,
    backups: Backups,
    ad: AdState,
    /// V110-U57 Ms left of a cut-out break at the last poll, when the playlist says.
    ad_left: Option<u64>,
    /// V108-N24 The variant last played, video and audio only: a replay keeps it read.
    last: [Option<usize>; 2],
}

impl<F: Fetch> Live<F> {
    pub fn new(fetch: F, login: &str, options: Options) -> Self {
        let backups = Backups::new(fetch.has_proxy());
        Self {
            fetch,
            login: login.to_owned(),
            options,
            state: Mutex::new(State {
                variants: None,
                listed: Vec::new(),
                spare: None,
                failed: None,
                out: HashMap::new(),
                backups,
                ad: AdState::None,
                ad_left: None,
                last: [None; 2],
            }),
            replay: None,
        }
    }

    /// V108-N24 Keeps what this session plays in `ring` (shared across a player's sessions).
    pub fn with_replay(mut self, ring: Shared) -> Self {
        self.replay = Some(ring);
        self
    }

    pub fn replay_ring(&self) -> Option<&Shared> {
        self.replay.as_ref()
    }

    /// V108-N24 The replay playlist (`audio`: the audio only track). Each request also reads
    /// the stream's playlist, so the replay grows while the player is behind, and ends with
    /// the stream.
    pub async fn replay(&self, audio: bool) -> Result<String> {
        let ring = self.replay.as_ref().ok_or_else(|| gone("no replay"))?;
        let last = self.state.lock().await.last[usize::from(audio)];
        if let Some(index) = last
            && let Err(e) = self.media(index).await
            && e.api_message().is_some_and(is_offline)
        {
            ring.lock().unwrap_or_else(|p| p.into_inner()).end();
        }
        let text = ring.lock().unwrap_or_else(|p| p.into_inner()).render(audio);
        text.ok_or_else(|| gone("nothing to replay"))
    }

    /// The master hls.js starts from, each variant at `<index>.m3u8`. Errors carry
    /// usher's reason, e.g. `Can not find channel` when offline.
    pub async fn master(&self) -> Result<String> {
        let mut st = self.state.lock().await;
        // V114-M31 The prefetched variants serve one request: a reload asks usher again.
        let spare = st.spare.take();
        let failed = st.failed.take();
        let now = Instant::now();
        let variants = match st.variants.as_ref().filter(|_| reusable(spare, now)) {
            Some(v) => v.clone(),
            None => match failed.filter(|(at, _)| reusable(Some(*at), now)) {
                Some((_, e)) => return Err(e),
                None => self.load(&mut st).await?,
            },
        };
        st.listed.clone_from(&variants);
        Ok(master::render(&variants, |i| format!("{i}.m3u8")))
    }

    /// V114-45 Fetches the token and the variants now, before hls.js asks: its master request
    /// waits on this one (same lock) and reuses what it got. A failure is left to that request,
    /// and a request that came first leaves nothing to do. V116-19 A slow failure (no answer in
    /// `MASTER_LIMIT`, no connection) is that request's answer too: asking again doubled the wait.
    pub async fn prefetch(&self) {
        let mut st = self.state.lock().await;
        if st.variants.is_some() {
            return;
        }
        match self.load(&mut st).await {
            Ok(_) => st.spare = Some(Instant::now()),
            Err(e) if slow(&e) => st.failed = Some((Instant::now(), again(&e))),
            Err(_) => {}
        }
    }

    /// P1 A master with only the audio, for players set to audio only.
    pub async fn audio_master(&self) -> Result<String> {
        let mut st = self.state.lock().await;
        let variants = match &st.variants {
            Some(v) => v.clone(),
            None => self.load(&mut st).await?,
        };
        st.listed.clone_from(&variants);
        let (i, v) = variants
            .iter()
            .enumerate()
            .find(|(_, v)| v.is_audio_only())
            .ok_or_else(|| gone("no audio only"))?;
        Ok(master::render(std::slice::from_ref(v), |_| format!("{i}.m3u8")))
    }

    /// V110-U57 Ms left of the cut-out break as of the last `media` call (only with no backup).
    pub async fn ad_left(&self) -> Option<u64> {
        self.state.lock().await.ad_left
    }

    /// The media playlist of variant `index`, and whether an ad break is on.
    pub async fn media(&self, index: usize) -> Result<(String, AdState)> {
        let mut st = self.state.lock().await;
        let now = match &st.variants {
            Some(v) => v.clone(),
            None => self.load(&mut st).await?,
        };
        let mut variant = numbered(&st.listed, &now, index).ok_or_else(|| gone("no such quality"))?;
        let main = match self.fetch.text(&variant.uri, Route::Main).await {
            Ok(text) => media::parse(&text),
            // The stream restarted or the session ran out: ask usher again, once.
            Err(Error::Api { status: 403 | 404 | 410, .. }) => {
                let fresh = self.load(&mut st).await?;
                variant = numbered(&st.listed, &fresh, index).ok_or_else(|| gone("no such quality"))?;
                media::parse(&self.fetch.text(&variant.uri, Route::Main).await?)
            }
            Err(e) => return Err(e),
        };

        let in_break = ads::in_break(&main);
        if !in_break && self.options.block_ads && ads::ahead(&main) {
            self.warm(&mut st).await;
        }
        let (source, from, ad) = if !in_break {
            st.backups.end_break();
            (0, main, AdState::None)
        } else if !self.options.block_ads {
            (0, main, AdState::Showing)
        } else {
            match self.backup(&mut st, &variant).await {
                Some((source, m)) => (source, m, AdState::Backup),
                None => (0, main, AdState::Waiting),
            }
        };
        st.ad = ad;
        st.ad_left = if ad == AdState::Waiting { ads::left_ms(&from) } else { None };
        let audio = variant.is_audio_only();
        st.last[usize::from(audio)] = Some(index);
        let out = st.out.entry((index, audio)).or_default();
        let before = out.next_seq();
        out.encode(&format!("{} {}", variant.id, variant.height()));
        if self.options.block_ads {
            out.push(source, from.target_duration, ads::live_segments(&from));
        } else {
            out.push(source, from.target_duration, &from.segments);
        }
        // Segments still being made could turn out to be ads: none while one plays at the
        // edge or one is announced past it (h4). Older ads in the window don't count, so
        // the stream picks up at once after a break.
        // V118-112 Nor, on Linux, while the stream keeps losing segments: WebKitGTK can hang on the
        // hole such a segment leaves, Chromium steps over it.
        let holds = cfg!(target_os = "linux") && out.ragged();
        if self.options.low_latency && !holds && !ads::in_break(&from) && !ads::ahead(&from) {
            out.push_prefetch(source, from.segments.last(), &from.prefetch);
        }
        if let Some(ring) = &self.replay {
            ring.lock()
                .unwrap_or_else(|p| p.into_inner())
                .record(index, audio, out.target(), out.since(before));
        }
        Ok((out.render(self.options.low_latency), ad))
    }

    #[cfg(feature = "mocks")]
    /// V1061 A segment of the mock HLS server (`seg/<variant>/<n>.ts`); no mock, no segment.
    pub async fn mock_segment(&self, path: &str) -> Result<Vec<u8>> {
        let base = self.fetch.mock_base().ok_or_else(|| gone("gone"))?;
        if !mock_path_ok(path) {
            return Err(gone("gone"));
        }
        self.fetch.bytes(&format!("{base}/seg/{path}")).await
    }

    async fn load(&self, st: &mut State) -> Result<Vec<Variant>> {
        // V116-19 Token and usher together get `MASTER_LIMIT`; the player waits a little longer.
        let text = tokio::time::timeout(MASTER_LIMIT, self.fetch.live_master(&self.login, Route::Main))
            .await
            .map_err(|_| too_slow())??;
        let variants: Vec<Variant> = master::parse(&text).into_iter().filter(|v| !v.portrait).collect();
        if variants.is_empty() {
            return Err(gone("no qualities"));
        }
        st.variants = Some(variants.clone());
        Ok(variants)
    }

    /// h4 An ad is announced past the edge: the backup tried first gets its master now, so
    /// the switch waits on one fetch less.
    async fn warm(&self, st: &mut State) {
        let Some(i) = st.backups.order(Instant::now()).first().copied() else { return };
        if st.backups.masters[i].is_none()
            && let Ok(text) = self.fetch.live_master(&self.login, st.backups.routes[i]).await
        {
            st.backups.masters[i] = Some(master::parse(&text));
        }
    }

    /// A backup's playlist that's all stream at its live edge. Source ids: 1 + backup.
    async fn backup(&self, st: &mut State, target: &Variant) -> Option<(u8, Media)> {
        let now = Instant::now();
        for i in st.backups.order(now) {
            let route = st.backups.routes[i];
            // A cached master may have gone stale: one fresh try.
            for fresh in [false, true] {
                if fresh || st.backups.masters[i].is_none() {
                    let Ok(text) = self.fetch.live_master(&self.login, route).await else { break };
                    st.backups.masters[i] = Some(master::parse(&text));
                }
                let Some(uri) = st.backups.masters[i]
                    .as_deref()
                    .and_then(|m| backup::closest(m, target))
                    .map(|v| v.uri.clone())
                else {
                    break;
                };
                match self.fetch.text(&uri, route).await {
                    Ok(text) => {
                        let m = media::parse(&text);
                        if m.segments.is_empty() || ads::in_break(&m) {
                            st.backups.has_ads(i);
                            break;
                        }
                        st.backups.clean(i);
                        return Some((i as u8 + 1, m));
                    }
                    Err(_) => st.backups.masters[i] = None,
                }
            }
        }
        st.backups.pause(now);
        None
    }
}

/// V118-61 The variant the player means by `index`: the one its master listed there, found again
/// among the stream's variants now (the closest when it's gone; sound only stays sound only).
fn numbered(listed: &[Variant], now: &[Variant], index: usize) -> Option<Variant> {
    let Some(asked) = listed.get(index) else { return now.get(index).cloned() };
    // The same list, as nearly always (a session that ran out): the same number.
    now.get(index)
        .filter(|v| v.id == asked.id && v.resolution == asked.resolution)
        .or_else(|| backup::closest(now, asked))
        .cloned()
}

/// V114-45 Variants prefetched at `spare` still serve a master request at `now`.
fn reusable(spare: Option<Instant>, now: Instant) -> bool {
    spare.is_some_and(|t| now.saturating_duration_since(t) < REUSE)
}

/// V116-19 No answer within `MASTER_LIMIT`.
fn too_slow() -> Error {
    Error::Api {
        status: 504,
        message: "Twitch didn't answer in time".into(),
    }
}

/// V116-19 A failure that took its time (no answer, no connection): not worth asking again at once.
fn slow(e: &Error) -> bool {
    e.is_network() || e.status() == Some(504)
}

/// V116-19 The same failure for the request that waited on it (`Error` doesn't clone), as the
/// player reads it (`app/src/player/protocol.rs`).
fn again(e: &Error) -> Error {
    let api = |status: u16, message: &str| Error::Api {
        status,
        message: message.into(),
    };
    match e {
        Error::Api { status, message } => api(*status, message),
        Error::Refused(code) => Error::Refused(code.clone()),
        Error::Network(_) => api(502, "network"),
        Error::Decode(_) => api(502, "unexpected answer"),
    }
}

/// usher's answer for a channel that isn't live.
fn is_offline(message: &str) -> bool {
    message.contains("Can not find channel") || message.contains("_or_offline")
}

pub(crate) fn gone(message: &str) -> Error {
    Error::Api {
        status: 404,
        message: message.into(),
    }
}

#[cfg(feature = "mocks")]
/// V1061 `[A-Za-z0-9_-]+(/[A-Za-z0-9_.-]+)*`, no `%`, no `.` or `..` segment.
fn mock_path_ok(path: &str) -> bool {
    let mut parts = path.split('/');
    let first = parts.next().unwrap_or("");
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    !first.is_empty()
        && first.chars().all(word)
        && parts.all(|p| !p.is_empty() && p != "." && p != ".." && p.chars().all(|c| word(c) || c == '.'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fetch::tests::Script;

    fn master_for(kind: &str) -> String {
        format!(
            "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=8000000,RESOLUTION=1920x1080,FRAME-RATE=60.000,STABLE-VARIANT-ID=\"1080p60\",IVS-NAME=\"1080p60\"\n\
             https://{kind}/1080.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=160000,CODECS=\"mp4a.40.2\",STABLE-VARIANT-ID=\"audio_only\"\nhttps://{kind}/audio.m3u8\n"
        )
    }

    /// Segments `from..to` at 2 s, from `host`; `ads` of them at the end are ads.
    fn playlist(host: &str, from: u64, to: u64, ads: u64) -> String {
        let mut s = format!("#EXTM3U\n#EXT-X-TARGETDURATION:6\n#EXT-X-MEDIA-SEQUENCE:{from}\n");
        for n in from..to {
            let title = if n >= to - ads { "Amazon|1" } else { "live" };
            let secs = n * 2;
            s += &format!(
                "#EXT-X-PROGRAM-DATE-TIME:2026-10-09T12:{:02}:{:02}.000Z\n#EXTINF:2.000,{title}\nhttps://{host}/{n}.ts\n",
                secs / 60,
                secs % 60
            );
        }
        s + &format!("#EXT-X-TWITCH-PREFETCH:https://{host}/{to}.ts\n")
    }

    fn script() -> Script {
        let s = Script::default();
        for kind in ["popout", "site", "embed", "mobile_web", "autoplay"] {
            s.masters.lock().unwrap().insert(kind, master_for(kind));
        }
        s
    }

    fn set(s: &Script, url: &str, text: String) {
        s.media.lock().unwrap().insert(url.into(), text);
    }

    fn uris(text: &str) -> Vec<&str> {
        text.lines().filter(|l| l.starts_with("https://")).collect()
    }

    const OPTIONS: Options = Options {
        low_latency: true,
        block_ads: true,
    };

    #[cfg(feature = "mocks")]
    #[test]
    fn mock_paths_are_plain() {
        for ok in ["360p30/1.ts", "a", "a/b/c.ts"] {
            assert!(mock_path_ok(ok), "{ok}");
        }
        for bad in ["", "..", "a/..", "../a", "a/%2e%2e/b", "%2e%2e/a", "a/./b", ".a", "a//b", "/a", "a/b/", "a?x", "a\\b", "a/b#c"] {
            assert!(!mock_path_ok(bad), "{bad}");
        }
    }

    #[cfg(feature = "mocks")]
    #[tokio::test]
    async fn mock_segment_needs_a_mock() {
        let s = script();
        let live = Live::new(&s, "xqc", OPTIONS);
        assert!(matches!(live.mock_segment("360p30/1.ts").await, Err(Error::Api { status: 404, .. })));
    }

    #[tokio::test]
    async fn master_lists_variants_by_index() {
        let s = script();
        let live = Live::new(&s, "xqc", OPTIONS);
        let text = live.master().await.unwrap();
        assert!(text.contains("\n0.m3u8\n") && text.contains("\n1.m3u8\n"));
        assert!(!text.contains("https://"), "the player never sees Twitch's addresses");
    }

    #[test]
    fn variants_are_reused_for_ten_seconds() {
        // V114-45
        let t = Instant::now();
        assert!(!reusable(None, t));
        assert!(reusable(Some(t), t));
        assert!(reusable(Some(t), t + Duration::from_millis(9_999)));
        assert!(!reusable(Some(t), t + REUSE));
        assert!(reusable(Some(t + Duration::from_secs(1)), t), "a clock read before the load still reuses");
    }

    #[tokio::test]
    async fn the_prefetched_master_serves_the_first_ask_only() {
        // V114-45 One usher call for open + hls.js's master; V114-M31 the next ask (a reload
        // within the window) goes to usher again.
        let s = script();
        let live = Live::new(&s, "xqc", OPTIONS);
        live.prefetch().await;
        let first = live.master().await.unwrap();
        live.audio_master().await.unwrap();
        assert_eq!(*s.asked.lock().unwrap(), ["master:popout"]);
        s.masters.lock().unwrap().insert("popout", master_for("popout2"));
        let second = live.master().await.unwrap();
        assert_eq!(*s.asked.lock().unwrap(), ["master:popout", "master:popout"]);
        assert_eq!(first, second, "the player sees indexes only");
        let st = live.state.lock().await;
        assert!(st.variants.as_ref().unwrap()[0].uri.contains("popout2"), "the fresh variants are kept");
    }

    #[tokio::test]
    async fn v114_m31_an_unused_prefetch_expires() {
        // hls.js never asked within the window: its late ask goes to usher.
        let s = script();
        let live = Live::new(&s, "xqc", OPTIONS);
        live.prefetch().await;
        live.state.lock().await.spare = Instant::now().checked_sub(REUSE);
        live.master().await.unwrap();
        assert_eq!(s.asked.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn v114_m31_a_master_that_came_first_leaves_the_prefetch_nothing_to_do() {
        let s = script();
        let live = Live::new(&s, "xqc", OPTIONS);
        live.master().await.unwrap();
        live.prefetch().await;
        live.master().await.unwrap();
        assert_eq!(s.asked.lock().unwrap().len(), 2, "two asks, two usher calls, none for the prefetch");
    }

    #[tokio::test]
    async fn v116_19_a_master_asked_while_the_prefetch_runs_waits_for_it() {
        // hls.js asks while usher is still answering the prefetch: one usher call between them.
        let s = script();
        *s.master_wait.lock().unwrap() = Duration::from_millis(80);
        let live = Live::new(&s, "xqc", OPTIONS);
        let (_, master) = tokio::join!(live.prefetch(), async {
            tokio::time::sleep(Duration::from_millis(10)).await;
            live.master().await
        });
        assert!(master.is_ok());
        assert_eq!(*s.asked.lock().unwrap(), ["master:popout"]);
    }

    #[tokio::test]
    async fn v116_19_a_slow_failure_is_not_asked_again_at_once() {
        // The prefetch got no answer in time: the master request that waited on it says so too,
        // instead of waiting the whole limit again.
        let s = script();
        *s.master_status.lock().unwrap() = Some(504);
        let live = Live::new(&s, "xqc", OPTIONS);
        live.prefetch().await;
        let e = live.master().await.unwrap_err();
        assert_eq!(e.status(), Some(504));
        assert_eq!(s.asked.lock().unwrap().len(), 1, "one usher call");
        // A later ask (a retry, Try again) asks usher afresh.
        *s.master_status.lock().unwrap() = None;
        assert!(live.master().await.is_ok());
        assert_eq!(s.asked.lock().unwrap().len(), 2);
    }

    #[test]
    fn v116_19_slow_failures() {
        assert!(slow(&too_slow()));
        assert!(!slow(&gone("Can not find channel")));
        assert_eq!(again(&too_slow()).status(), Some(504));
        assert!(MASTER_LIMIT > Duration::from_secs(20), "more than the client's 20 s");
        // V116-21 Rust answers before the player gives up (`MASTER_WAIT_MS`, 30 s, recheck.ts).
        assert!(MASTER_LIMIT < Duration::from_secs(30), "before the player's 30 s");
    }

    #[tokio::test]
    async fn a_failed_prefetch_is_asked_again() {
        // V114-45 Offline at open: nothing is kept, the master request asks usher itself.
        let s = script();
        s.masters.lock().unwrap().remove("popout");
        let live = Live::new(&s, "xqc", OPTIONS);
        live.prefetch().await;
        s.masters.lock().unwrap().insert("popout", master_for("popout"));
        assert!(live.master().await.is_ok());
        assert_eq!(s.asked.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn a_break_plays_from_a_clean_backup_and_comes_back() {
        let s = script();
        let live = Live::new(&s, "xqc", OPTIONS);
        set(&s, "https://popout/1080.m3u8", playlist("main", 0, 5, 0));
        let (text, ad) = live.media(0).await.unwrap();
        assert_eq!(ad, AdState::None);
        assert_eq!(uris(&text).last(), Some(&"https://main/5.ts"), "prefetch listed");

        // Ads on the stream; site has ads too, embed is clean.
        set(&s, "https://popout/1080.m3u8", playlist("main", 2, 9, 3));
        set(&s, "https://site/1080.m3u8", playlist("site", 2, 9, 2));
        set(&s, "https://embed/1080.m3u8", playlist("embed", 2, 9, 0));
        let (text, ad) = live.media(0).await.unwrap();
        assert_eq!(ad, AdState::Backup);
        let list = uris(&text);
        assert!(!list.iter().any(|u| u.contains("main/6") || u.contains("Amazon")));
        assert_eq!(list[6..], ["https://embed/6.ts", "https://embed/7.ts", "https://embed/8.ts", "https://embed/9.ts"]);
        assert_eq!(text.matches("#EXT-X-DISCONTINUITY\n").count(), 1);

        // Next poll: the backup that worked is asked first, site isn't asked again.
        s.asked.lock().unwrap().clear();
        set(&s, "https://popout/1080.m3u8", playlist("main", 3, 10, 4));
        set(&s, "https://embed/1080.m3u8", playlist("embed", 3, 10, 0));
        let (_, ad) = live.media(0).await.unwrap();
        assert_eq!(ad, AdState::Backup);
        assert_eq!(*s.asked.lock().unwrap(), ["https://popout/1080.m3u8", "https://embed/1080.m3u8"]);

        // The break is over: back on the stream after what the backup played.
        set(&s, "https://popout/1080.m3u8", playlist("main", 8, 13, 0));
        let (text, ad) = live.media(0).await.unwrap();
        assert_eq!(ad, AdState::None);
        let list = uris(&text);
        assert_eq!(list[list.len() - 3..], ["https://main/11.ts", "https://main/12.ts", "https://main/13.ts"]);
        assert_eq!(text.matches("#EXT-X-DISCONTINUITY\n").count(), 2);
    }

    #[tokio::test]
    async fn without_a_clean_backup_the_break_is_cut_out() {
        let s = script();
        let live = Live::new(&s, "xqc", OPTIONS);
        set(&s, "https://popout/1080.m3u8", playlist("main", 0, 4, 0));
        live.media(0).await.unwrap();
        set(&s, "https://popout/1080.m3u8", announce(&playlist("main", 1, 7, 3), 4));
        for kind in ["site", "embed", "mobile_web", "autoplay"] {
            set(&s, &format!("https://{kind}/1080.m3u8"), playlist(kind, 1, 7, 3));
        }
        let (text, ad) = live.media(0).await.unwrap();
        assert_eq!(ad, AdState::Waiting);
        // V110-U57 The ad runs 8 s to 38 s; the newest segment ends at 14 s.
        assert_eq!(live.ad_left().await, Some(24_000));
        assert!(!text.contains("Amazon") && !text.contains("main/6.ts"));
        assert!(!text.contains("/7.ts"), "no prefetch during a break");

        // Paused: the next poll doesn't ask the backups again.
        s.asked.lock().unwrap().clear();
        live.media(0).await.unwrap();
        assert_eq!(*s.asked.lock().unwrap(), ["https://popout/1080.m3u8"]);

        // Live again: playback goes on, marked as a jump.
        set(&s, "https://popout/1080.m3u8", playlist("main", 6, 11, 0));
        let (text, ad) = live.media(0).await.unwrap();
        assert_eq!(ad, AdState::None);
        assert!(text.contains("https://main/10.ts"));
        assert_eq!(text.matches("#EXT-X-DISCONTINUITY\n").count(), 1);
    }

    /// `text` with a stitched ad announced from segment `at` on, 30 s.
    fn announce(text: &str, at: u64) -> String {
        let secs = at * 2;
        let range = format!(
            "#EXT-X-DATERANGE:ID=\"stitched-ad-{at}\",CLASS=\"twitch-stitched-ad\",START-DATE=\"2026-10-09T12:{:02}:{:02}.000Z\",DURATION=30.0\n",
            secs / 60,
            secs % 60
        );
        text.replacen("#EXT-X-PROGRAM-DATE-TIME", &(range + "#EXT-X-PROGRAM-DATE-TIME"), 1)
    }

    #[tokio::test]
    async fn an_announced_ad_lists_no_prefetch_and_warms_a_backup() {
        // h4 The next segment will be an ad: it isn't listed as stream, and the first
        // backup's master is fetched now, before the break.
        let s = script();
        let live = Live::new(&s, "xqc", OPTIONS);
        set(&s, "https://popout/1080.m3u8", playlist("main", 0, 4, 0));
        live.media(0).await.unwrap();
        s.asked.lock().unwrap().clear();
        set(&s, "https://popout/1080.m3u8", announce(&playlist("main", 1, 5, 0), 5));
        let (text, ad) = live.media(0).await.unwrap();
        assert_eq!(ad, AdState::None);
        assert!(!text.contains("main/5.ts"), "{text}");
        assert_eq!(*s.asked.lock().unwrap(), ["https://popout/1080.m3u8", "master:site"]);
        // Asked once: the master stays for the break.
        s.asked.lock().unwrap().clear();
        live.media(0).await.unwrap();
        assert_eq!(*s.asked.lock().unwrap(), ["https://popout/1080.m3u8"]);
    }

    /// The playlist without segment `n`: it never came, the stream goes on after it.
    fn without(text: &str, n: u64) -> String {
        let entry = format!("https://main/{n}.ts\n");
        let before = text.split(&entry).next().unwrap();
        let start = before.rfind("#EXT-X-PROGRAM-DATE-TIME").unwrap();
        format!("{}{}", &text[..start], &text[before.len() + entry.len()..])
    }

    #[tokio::test]
    async fn on_linux_a_stream_that_loses_segments_isnt_listed_ahead() {
        // V118-112 4 never comes: 5 was listed ahead without the mark. From then on only what is there.
        let s = script();
        let live = Live::new(&s, "xqc", OPTIONS);
        let first = playlist("main", 0, 4, 0).replace("main/4.ts", "main/5.ts");
        set(&s, "https://popout/1080.m3u8", first);
        let (text, _) = live.media(0).await.unwrap();
        assert_eq!(uris(&text).last(), Some(&"https://main/5.ts"));
        set(&s, "https://popout/1080.m3u8", without(&playlist("main", 1, 7, 0), 4));
        let (text, _) = live.media(0).await.unwrap();
        let last = if cfg!(target_os = "linux") { "https://main/6.ts" } else { "https://main/7.ts" };
        assert_eq!(uris(&text).last(), Some(&last), "{text}");
        assert!(text.contains("#EXT-X-DISCONTINUITY\n#EXT-X-PROGRAM-DATE-TIME:2026-10-09T12:00:12.000Z\n"), "{text}");
    }

    #[tokio::test]
    async fn the_list_grows_on_across_both_switches() {
        // h4 Each switch: the new source's finished segments were listed already (the old
        // one's prefetch ran ahead), its own prefetch carries the list on.
        let s = script();
        let live = Live::new(&s, "xqc", OPTIONS);
        set(&s, "https://popout/1080.m3u8", playlist("main", 0, 5, 0));
        let (text, _) = live.media(0).await.unwrap();
        assert_eq!(uris(&text).last(), Some(&"https://main/5.ts"));
        // The ad starts at 5, the backup is at 5 too: 5 was listed, 6 comes from the backup.
        set(&s, "https://popout/1080.m3u8", playlist("main", 1, 6, 1));
        set(&s, "https://site/1080.m3u8", playlist("site", 1, 6, 0));
        let (text, ad) = live.media(0).await.unwrap();
        assert_eq!(ad, AdState::Backup);
        assert_eq!(uris(&text).last(), Some(&"https://site/6.ts"));
        assert!(text.contains("#EXT-X-DISCONTINUITY\n#EXT-X-PROGRAM-DATE-TIME:2026-10-09T12:00:12.000Z\n#EXTINF:2.000,live\nhttps://site/6.ts"), "{text}");
        // Over, an ad still in the window: the stream's prefetch goes on at once.
        let over = playlist("main", 2, 7, 0).replace("live\nhttps://main/5.ts", "Amazon|1\nhttps://main/5.ts");
        set(&s, "https://popout/1080.m3u8", over);
        let (text, ad) = live.media(0).await.unwrap();
        assert_eq!(ad, AdState::None);
        assert_eq!(uris(&text).last(), Some(&"https://main/7.ts"), "{text}");
        assert_eq!(text.matches("#EXT-X-DISCONTINUITY\n").count(), 2);
    }

    #[tokio::test]
    async fn the_replay_keeps_what_was_served_without_ads_and_ends_with_the_stream() {
        // V108-N24
        let s = script();
        let ring = crate::replay::Replay::shared(5);
        let live = Live::new(&s, "xqc", OPTIONS).with_replay(ring.clone());
        assert!(live.replay(false).await.is_err(), "nothing played yet");
        set(&s, "https://popout/1080.m3u8", playlist("main", 0, 5, 0));
        live.media(0).await.unwrap();
        set(&s, "https://popout/1080.m3u8", playlist("main", 2, 9, 3));
        set(&s, "https://site/1080.m3u8", playlist("site", 2, 9, 0));
        live.media(0).await.unwrap();
        // Behind: each replay request reads the stream on.
        set(&s, "https://popout/1080.m3u8", playlist("main", 7, 12, 0));
        let text = live.replay(false).await.unwrap();
        let list = uris(&text);
        assert!(!list.iter().any(|u| u.contains("main/6") || u.contains("main/7") || u.contains("main/8")), "{text}");
        assert_eq!(list.first(), Some(&"https://main/0.ts"));
        assert_eq!(list.last(), Some(&"https://main/12.ts"), "{text}");
        assert!(!text.contains("PLAYLIST-TYPE") && !text.contains("ENDLIST"));
        assert!(live.replay(true).await.is_err(), "no audio only played");
        // Offline: the replay ends.
        s.masters.lock().unwrap().clear();
        s.media.lock().unwrap().clear();
        let text = live.replay(false).await.unwrap();
        assert!(text.ends_with("#EXT-X-ENDLIST\n"), "{text}");
    }

    #[tokio::test]
    async fn the_proxy_goes_before_autoplay() {
        let mut s = script();
        s.proxy = true;
        s.masters.lock().unwrap().insert("proxy", master_for("proxy"));
        let live = Live::new(&s, "xqc", OPTIONS);
        set(&s, "https://popout/1080.m3u8", playlist("main", 0, 6, 2));
        for kind in ["site", "embed", "mobile_web", "autoplay"] {
            set(&s, &format!("https://{kind}/1080.m3u8"), playlist(kind, 0, 6, 2));
        }
        set(&s, "https://proxy/1080.m3u8", playlist("proxy", 0, 6, 0));
        let (text, ad) = live.media(0).await.unwrap();
        assert_eq!(ad, AdState::Backup);
        assert!(text.contains("https://proxy/5.ts"));
        assert!(!s.asked.lock().unwrap().iter().any(|a| a.contains("autoplay")));
    }

    #[tokio::test]
    async fn audio_only_master() {
        let s = script();
        let live = Live::new(&s, "xqc", OPTIONS);
        let text = live.audio_master().await.unwrap();
        assert_eq!(text.matches("#EXT-X-STREAM-INF").count(), 1);
        assert!(text.contains("CODECS=\"mp4a.40.2\"") && text.ends_with("\n1.m3u8\n"));
    }

    #[tokio::test]
    async fn blocking_off_shows_the_ads() {
        let s = script();
        let live = Live::new(&s, "xqc", Options { low_latency: false, block_ads: false });
        set(&s, "https://popout/1080.m3u8", playlist("main", 0, 4, 2));
        let (text, ad) = live.media(0).await.unwrap();
        assert_eq!(ad, AdState::Showing);
        assert_eq!(uris(&text).len(), 4);
    }

    #[tokio::test]
    async fn offline_and_restarted_streams() {
        let s = Script::default();
        let live = Live::new(&s, "xqc", OPTIONS);
        let e = live.master().await.unwrap_err();
        assert_eq!(e.api_message(), Some("Can not find channel"));

        // The media playlist went away: usher is asked again.
        let s = script();
        let live = Live::new(&s, "xqc", OPTIONS);
        live.master().await.unwrap();
        s.masters.lock().unwrap().insert("popout", master_for("popout2"));
        set(&s, "https://popout2/1080.m3u8", playlist("main", 0, 3, 0));
        let (text, _) = live.media(0).await.unwrap();
        assert!(text.contains("https://main/2.ts"));
    }

    /// 1080p60, 720p60, 480p30 and audio of `names`, each at `https://<kind>/<name>.m3u8`.
    fn ladder(kind: &str, names: &[&str]) -> String {
        names.iter().fold(String::from("#EXTM3U\n"), |s, n| {
            let size = match *n {
                "1080" => "RESOLUTION=1920x1080,FRAME-RATE=60.000,",
                "720" => "RESOLUTION=1280x720,FRAME-RATE=60.000,",
                "480" => "RESOLUTION=852x480,FRAME-RATE=30.000,",
                _ => "",
            };
            s + &format!("#EXT-X-STREAM-INF:BANDWIDTH=1000,{size}STABLE-VARIANT-ID=\"{n}\"\nhttps://{kind}/{n}.m3u8\n")
        })
    }

    #[tokio::test]
    async fn v118_a_restart_with_other_qualities_keeps_the_players_numbers() {
        // The player got 1080, 720, 480, audio as 0..3. The stream comes back without 1080: by the
        // bare number 480p (2) would play sound only, 720p (1) would play 480p.
        let s = script();
        s.masters.lock().unwrap().insert("popout", ladder("a", &["1080", "720", "480", "audio"]));
        for q in ["1080", "720", "480", "audio"] {
            set(&s, &format!("https://a/{q}.m3u8"), playlist(&format!("a{q}"), 0, 5, 0));
        }
        let live = Live::new(&s, "xqc", OPTIONS);
        live.master().await.unwrap();
        for i in 0..4 {
            live.media(i).await.unwrap();
        }
        s.media.lock().unwrap().clear();
        s.masters.lock().unwrap().insert("popout", ladder("b", &["720", "480", "audio"]));
        for q in ["720", "480", "audio"] {
            set(&s, &format!("https://b/{q}.m3u8"), playlist(&format!("b{q}"), 5, 9, 0));
        }
        for (i, q) in [(2, "480"), (1, "720"), (0, "720"), (3, "audio")] {
            // The second ask goes to the kept variants.
            for _ in 0..2 {
                let (text, _) = live.media(i).await.unwrap();
                let want = format!("https://b{q}/8.ts");
                assert!(text.contains(&want), "number {i} plays {q}: {text}");
            }
        }
        // A new master is numbered by what there is now.
        assert_eq!(live.master().await.unwrap().matches("STREAM-INF").count(), 3);
        // What number 1 already listed (720p, up to its prefetch) stays, each moment only once; 480p
        // goes on from there with a mark.
        set(&s, "https://b/480.m3u8", playlist("b480", 5, 12, 0));
        let (text, _) = live.media(1).await.unwrap();
        let (before, after) = text.rsplit_once("#EXT-X-DISCONTINUITY\n").unwrap();
        assert!(before.ends_with("https://b720/9.ts\n"), "{text}");
        assert_eq!(uris(after), ["https://b480/10.ts", "https://b480/11.ts", "https://b480/12.ts"]);
    }

    #[tokio::test]
    async fn v118_61_a_number_that_was_sound_only_starts_its_video_afresh() {
        // Audio only played as number 1. A new master lists one more quality: number 1 is video now,
        // and its list mustn't start with segments without a picture.
        let s = script();
        s.masters.lock().unwrap().insert("popout", ladder("a", &["720", "audio"]));
        set(&s, "https://a/audio.m3u8", playlist("aaudio", 0, 5, 0));
        let live = Live::new(&s, "xqc", OPTIONS);
        live.master().await.unwrap();
        live.media(1).await.unwrap();
        s.masters.lock().unwrap().insert("popout", ladder("b", &["1080", "720", "audio"]));
        set(&s, "https://b/720.m3u8", playlist("b720", 0, 6, 0));
        live.master().await.unwrap();
        let (text, _) = live.media(1).await.unwrap();
        assert!(!text.contains("aaudio"), "{text}");
        assert!(text.contains("https://b720/0.ts"));
    }

    #[tokio::test]
    async fn v118_another_quality_under_the_same_number_is_marked() {
        // The new session goes on in time, without a gap: hls.js needs the mark for the new encode.
        let s = script();
        s.masters.lock().unwrap().insert("popout", ladder("a", &["1080", "audio"]));
        set(&s, "https://a/1080.m3u8", playlist("a1080", 0, 5, 0));
        let live = Live::new(&s, "xqc", OPTIONS);
        live.master().await.unwrap();
        live.media(0).await.unwrap();
        s.media.lock().unwrap().clear();
        s.masters.lock().unwrap().insert("popout", ladder("b", &["720", "audio"]));
        set(&s, "https://b/720.m3u8", playlist("b720", 0, 9, 0));
        let (text, _) = live.media(0).await.unwrap();
        assert_eq!(text.matches("#EXT-X-DISCONTINUITY\n").count(), 1, "{text}");
        // The same quality again is no change.
        let (text, _) = live.media(0).await.unwrap();
        assert_eq!(text.matches("#EXT-X-DISCONTINUITY\n").count(), 1);
    }
}
