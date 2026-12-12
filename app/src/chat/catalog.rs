//! Chat data from GQL (1.9, 1.40): badges and cheermotes, global once per run and per
//! channel on join (V108-BD read again for a badge they lack, `badge_refresh`); reward names for redemptions; the pinned message, read on join and
//! again when Hermes says it changed (`live.rs`), plus every 5 minutes while on screen.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cyex_chat::build::Me;
use cyex_chat::model::{ChatMessage, Fragment, Pinned, Provider, Sender};
use cyex_chat::tokenize::{Input, NoEmotes, tokenize};
use cyex_twitch::gql::{self, BadgeInfo, ChannelChat, Cheermote, PinFragment, PinnedMessage, SourceRoom};
use serde::Serialize;
use tauri::{AppHandle, Manager};
use ts_rs::TS;

use super::badge_refresh::{Scope, Throttle};
use super::{Chat, RoomKey, queue};
use crate::auth::Auth;

const PIN_POLL: Duration = Duration::from_secs(300);

#[derive(Default)]
pub struct Catalogs {
    /// V108-BD Replaced when a re-read finds new badges (`badge_refresh`).
    global: Mutex<Option<Arc<GlobalCatalog>>>,
    /// V108-BD One first read of the global catalog at a time.
    global_once: tokio::sync::Mutex<()>,
    channels: Mutex<HashMap<String, Arc<ChannelChat>>>,
    /// V108-C10 Shared Chat source rooms (name, picture, badges) by room id, kept for the run.
    sources: Mutex<HashMap<String, Arc<SourceRoom>>>,
    /// V108-BD When each catalog was last read, and re-reads on their way.
    reads: Mutex<Throttle>,
}

/// V108-C10 Most source rooms kept; past it the list starts over.
const SOURCES_MAX: usize = 64;

/// Global badges and cheermotes, sent to the UI once.
#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GlobalCatalog {
    pub badges: Vec<BadgeInfo>,
    pub cheermotes: Vec<Cheermote>,
    #[serde(skip)]
    cheer_colors: Vec<(u32, String)>,
}

/// One channel's badges and cheermotes. Looked up before the global ones.
#[derive(Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ChannelCatalog {
    pub channel_id: String,
    pub badges: Vec<BadgeInfo>,
    pub cheermotes: Vec<Cheermote>,
}

impl Catalogs {
    /// V107-Bn The global catalog, if it loaded.
    pub fn global_cached(&self) -> Option<Arc<GlobalCatalog>> {
        self.global.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    /// V108-BD The read times, under their lock.
    pub(super) fn throttle<T>(&self, f: impl FnOnce(&mut Throttle) -> T) -> T {
        f(&mut self.reads.lock().unwrap_or_else(|p| p.into_inner()))
    }

    fn was_read(&self, scope: Scope) {
        self.throttle(|t| t.read(scope, Instant::now()));
    }
}

pub fn init(app: &AppHandle) {
    app.manage(Catalogs::default());
    app.state::<Chat>().channels.hook(on_channel);
    super::badge_refresh::spawn(app);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(PIN_POLL).await;
            poll_pins(&app).await;
        }
    });
}

/// Read once, then kept (V108-BD until a re-read replaces it).
pub async fn global(app: &AppHandle) -> Result<Arc<GlobalCatalog>, String> {
    let catalogs = app.state::<Catalogs>();
    if let Some(g) = catalogs.global_cached() {
        return Ok(g);
    }
    let _one = catalogs.global_once.lock().await;
    if let Some(g) = catalogs.global_cached() {
        return Ok(g);
    }
    read_global(app).await
}

/// V108-BD Reads the global catalog and keeps it, in place of the one before.
pub(super) async fn read_global(app: &AppHandle) -> Result<Arc<GlobalCatalog>, String> {
    let http = app.state::<Auth>().http.clone();
    let g = gql::global_chat(&http).await.map_err(|e| e.to_string())?;
    let g = Arc::new(GlobalCatalog {
        badges: g.badges,
        cheermotes: g.cheermotes,
        cheer_colors: g.cheer_colors,
    });
    let catalogs = app.state::<Catalogs>();
    *catalogs.global.lock().unwrap_or_else(|p| p.into_inner()) = Some(g.clone());
    catalogs.was_read(Scope::Global);
    Ok(g)
}

/// Cached while the channel is joined, unless `fresh`. `None` if the channel doesn't exist.
pub async fn channel(app: &AppHandle, login: &str, fresh: bool) -> Result<Option<Arc<ChannelChat>>, String> {
    if !fresh && let Some(c) = cached(app, login) {
        return Ok(Some(c));
    }
    let colors = global(app).await.map(|g| g.cheer_colors.clone()).unwrap_or_default();
    let http = app.state::<Auth>().http.clone();
    let Some(c) = gql::channel_chat(&http, login, &colors).await.map_err(|e| e.to_string())? else {
        return Ok(None);
    };
    let c = Arc::new(c);
    let catalogs = app.state::<Catalogs>();
    catalogs.was_read(Scope::Channel(login.to_owned()));
    let mut map = catalogs.channels.lock().unwrap_or_else(|p| p.into_inner());
    // V107-R16 Only joined channels are kept; checked under this lock, so a leave's `Gone`
    // (fired after the registry changed) can't miss an insert.
    if app.state::<Chat>().channels.joined(login) {
        map.insert(login.to_owned(), c.clone());
    }
    Ok(Some(c))
}

/// V108-C10 A Shared Chat line's source room, read once per room id.
pub async fn source(app: &AppHandle, room_id: &str) -> Result<Arc<SourceRoom>, String> {
    if let Some(b) = source_cached(app, room_id) {
        return Ok(b);
    }
    read_source(app, room_id).await
}

/// V108-BD A source room as last read, if it was.
pub(super) fn source_cached(app: &AppHandle, room_id: &str) -> Option<Arc<SourceRoom>> {
    let catalogs = app.state::<Catalogs>();
    catalogs.sources.lock().unwrap_or_else(|p| p.into_inner()).get(room_id).cloned()
}

/// V108-BD Reads a source room and keeps it, in place of the one before.
pub(super) async fn read_source(app: &AppHandle, room_id: &str) -> Result<Arc<SourceRoom>, String> {
    let http = app.state::<Auth>().http.clone();
    let b = Arc::new(gql::source_badges(&http, room_id).await.map_err(|e| e.to_string())?);
    let catalogs = app.state::<Catalogs>();
    catalogs.was_read(Scope::Room(room_id.to_owned()));
    let mut map = catalogs.sources.lock().unwrap_or_else(|p| p.into_inner());
    if map.len() >= SOURCES_MAX {
        map.clear();
    }
    map.insert(room_id.to_owned(), b.clone());
    Ok(b)
}

/// X6 A Twitch badge's 2x picture: the channel's own first, then the global one.
pub fn badge_url(app: &AppHandle, login: &str, set: &str, version: &str) -> Option<String> {
    let hit = |b: &&BadgeInfo| b.set == set && b.version == version;
    if let Some(c) = cached(app, login)
        && let Some(b) = c.badges.iter().find(hit)
    {
        return Some(b.image2x.clone());
    }
    let global = app.state::<Catalogs>().global_cached()?;
    global.badges.iter().find(hit).map(|b| b.image2x.clone())
}

/// V107-R1/R16 A channel's last chat closed: its catalog goes. Asked for again, it's read again.
fn on_channel(app: &AppHandle, e: &super::channels::Event) {
    if let super::channels::Event::Gone { login, .. } = e
        && let Some(c) = app.try_state::<Catalogs>()
    {
        c.channels.lock().unwrap_or_else(|p| p.into_inner()).remove(*login);
        c.throttle(|t| t.forget(&Scope::Channel((*login).to_owned())));
    }
}

pub fn cached(app: &AppHandle, login: &str) -> Option<Arc<ChannelChat>> {
    app.state::<Catalogs>()
        .channels
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get(login)
        .cloned()
}

pub fn channel_view(c: &ChannelChat) -> ChannelCatalog {
    ChannelCatalog {
        channel_id: c.channel_id.clone(),
        badges: c.badges.clone(),
        cheermotes: c.cheermotes.clone(),
    }
}

/// After a fresh join: reward names into the room, the channel's emotes, history once
/// they're in (C1, `history` lines at most), then the current pin. `epoch`: the room's
/// join, so history for one that was closed meanwhile is dropped (V108-C01).
pub fn load_for_room(app: AppHandle, key: RoomKey, generation: u64, history: Option<u32>, epoch: u64) {
    tauri::async_runtime::spawn(async move {
        let c = match channel(&app, &key.1, false).await {
            Ok(Some(c)) => c,
            Ok(None) => {
                if let Some(lines) = history {
                    super::session::load_history(app.clone(), key, lines, epoch);
                }
                return;
            }
            Err(e) => {
                eprintln!("chat: no catalog for {}: {e}", key.1);
                if let Some(lines) = history {
                    super::session::load_history(app.clone(), key, lines, epoch);
                }
                return;
            }
        };
        // V107-R16 A join that's over drops its result; the first id fires `Known` (emotes, live).
        if !app.state::<Chat>().channels.known(&app, &key.1, generation, &c.channel_id)
            || !super::room_open(&app, &key)
        {
            return;
        }
        // V109-F80 A chat Twitch keeps from a banned account gets no ROOMSTATE: the id comes from here.
        {
            let chat = app.state::<Chat>();
            let mut inner = chat.lock();
            if let Some(entry) = inner.rooms.get_mut(&key)
                && let Some(ev) = entry.room.learn_channel_id(&c.channel_id)
            {
                queue(entry, [ev], &chat.wake);
            }
        }
        if let Some(a) = super::account_of(&key.0) {
            crate::emotes::join_account(&app, a, &c.channel_id);
        }
        if let Some(lines) = history {
            crate::emotes::ready(&app, &key.1, std::time::Duration::from_secs(4)).await;
            super::session::load_history(app.clone(), key.clone(), lines, epoch);
        }
        let mut rewards: HashMap<String, (String, u32)> = c
            .points
            .iter()
            .flat_map(|p| p.custom.iter())
            .map(|r| (r.id.clone(), (r.title.clone(), r.cost)))
            .collect();
        // V108-C28 The points highlight arrives without an id: key it by its msg-id.
        if let Some(a) = c
            .points
            .iter()
            .flat_map(|p| p.automatic.iter())
            .find(|a| a.kind == "SEND_HIGHLIGHTED_MESSAGE")
        {
            rewards.insert("highlighted-message".to_owned(), ("Highlight My Message".to_owned(), a.cost));
        }
        {
            let chat = app.state::<Chat>();
            let mut inner = chat.lock();
            if let Some(entry) = inner.rooms.get_mut(&key) {
                entry.room.set_rewards(rewards);
            }
        }
        refresh_pin(&app, &key, &c.channel_id).await;
    });
}

/// A view opened on a room that was joined already: its pin may be old.
pub fn refresh_pin_now(app: AppHandle, key: RoomKey) {
    tauri::async_runtime::spawn(async move {
        if let Some(c) = cached(&app, &key.1) {
            refresh_pin(&app, &key, &c.channel_id).await;
        }
    });
}

/// Rooms on screen only. Tabs in the background catch up when shown.
async fn poll_pins(app: &AppHandle) {
    let rooms: Vec<RoomKey> = {
        let chat = app.state::<Chat>();
        let inner = chat.lock();
        inner
            .rooms
            .iter()
            .filter(|(_, e)| !e.views.is_empty())
            .map(|(k, _)| k.clone())
            .collect()
    };
    for key in rooms {
        if let Some(c) = cached(app, &key.1) {
            refresh_pin(app, &key, &c.channel_id).await;
        }
    }
}

/// Twitch, or in test builds the hype mock when it is set (V110-T06: pins).
fn pin_http(app: &AppHandle) -> cyex_twitch::Http {
    let http = app.state::<Auth>().http.clone();
    #[cfg(feature = "mocks")]
    let http = super::hype_mock::http(app, http);
    http
}

pub(super) async fn refresh_pin(app: &AppHandle, key: &RoomKey, channel_id: &str) {
    let http = pin_http(app);
    let Ok(pin) = gql::pinned(&http, channel_id).await else { return };
    let chat = app.state::<Chat>();
    let mut inner = chat.lock();
    let Some(entry) = inner.rooms.get_mut(key) else { return };
    let me = entry.room.me().cloned();
    let pin = pin.map(|p| to_pinned(p, me.as_ref(), entry.room.colors()));
    if let Some(ev) = entry.room.set_pinned(pin) {
        queue(entry, [ev], &chat.wake);
    }
}

/// V107 The channel's pin, read once, into every room open on it (one per account).
pub(super) async fn refresh_pins(app: &AppHandle, login: &str, channel_id: &str) {
    let http = pin_http(app);
    let Ok(mut pin) = gql::pinned(&http, channel_id).await else { return };
    let chat = app.state::<Chat>();
    let mut inner = chat.lock();
    let mut shared: Option<Option<Pinned>> = None;
    for ((_, l), entry) in inner.rooms.iter_mut() {
        if l != login {
            continue;
        }
        let base = shared.get_or_insert_with(|| pin.take().map(|p| to_pinned(p, None, entry.room.colors())));
        let me = entry.room.me().cloned();
        let mine = base.clone().map(|mut p| {
            if own_pin(&p, me.as_ref()) {
                p.message.flags = vec![cyex_chat::model::Flag::Own];
            }
            p
        });
        if let Some(ev) = entry.room.set_pinned(mine) {
            queue(entry, [ev], &chat.wake);
        }
    }
}

/// The pinned message is ours.
fn own_pin(p: &Pinned, me: Option<&Me>) -> bool {
    me.is_some_and(|m| p.message.sender.as_ref().is_some_and(|s| s.id == m.user_id))
}

/// rc-1 Text pieces go through the chat tokenizer, so links in a pin are links like in chat.
fn pin_body(fragments: Vec<PinFragment>) -> Vec<Fragment> {
    let mut body = Vec::new();
    for f in fragments {
        match f {
            PinFragment::Text(text) => {
                let input = Input {
                    text: &text,
                    sender: "",
                    emotes: "",
                    gifs: "",
                    bits: 0,
                };
                body.extend(tokenize(&input, &[], &NoEmotes).body);
            }
            PinFragment::Emote { id, name } => body.push(Fragment::emote(Provider::Twitch, id, name)),
            PinFragment::Mention { text, login } => body.push(Fragment::Mention { text, login }),
        }
    }
    body
}

/// V110-B5 An RFC 3339 time in ms, 0 when missing or unreadable.
fn sent_ms(at: Option<&str>) -> i64 {
    use time::{OffsetDateTime, format_description::well_known::Rfc3339};
    at.and_then(|t| OffsetDateTime::parse(t, &Rfc3339).ok())
        .map_or(0, |t| i64::try_from(t.unix_timestamp_nanos() / 1_000_000).unwrap_or(0))
}

fn to_pinned(p: PinnedMessage, me: Option<&Me>, colors: &mut cyex_chat::build::Colors) -> Pinned {
    let sender = p.sender.map(|s| {
        let raw = s
            .color
            .clone()
            .unwrap_or_else(|| cyex_chat::build::sender::default_color(&s.id, &s.login).to_owned());
        Sender {
            color: colors.get(&raw),
            badges: Vec::new(),
            id: s.id,
            login: s.login,
            display: s.display_name,
        }
    });
    let body = pin_body(p.fragments);
    let own = me.is_some_and(|m| sender.as_ref().is_some_and(|s| s.id == m.user_id));
    Pinned {
        id: p.id,
        by: p.pinned_by,
        by_login: p.pinned_by_login,
        starts_at: p.starts_at,
        ends_at: p.ends_at,
        paid: p.kind == "PAID",
        message: ChatMessage {
            id: p.message_id,
            // V110-B5 When it was sent; 0 when Twitch didn't say (the banner then shows no time).
            ts: sent_ms(p.sent_at.as_deref()),
            sender: sender.map(std::sync::Arc::new),
            body,
            notice: None,
            reply: None,
            reward: None,
            source: None,
            flags: if own { vec![cyex_chat::model::Flag::Own] } else { Vec::new() },
            meta: cyex_chat::model::Meta::default(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v110_b5_a_pin_keeps_when_its_message_was_sent() {
        assert_eq!(sent_ms(Some("2026-11-10T14:03:00Z")), 1_794_319_380_000);
        assert_eq!(sent_ms(None), 0);
        assert_eq!(sent_ms(Some("yesterday")), 0);
    }

    #[test]
    fn pin_links_are_links() {
        let body = pin_body(vec![
            PinFragment::Text("merch at https://example.com/shop, ".into()),
            PinFragment::Emote {
                id: "25".into(),
                name: "Kappa".into(),
            },
        ]);
        assert_eq!(body[0], Fragment::text("merch at "));
        assert!(
            matches!(&body[1], Fragment::Link { url, host, .. } if url == "https://example.com/shop" && host == "example.com")
        );
        assert_eq!(body[2], Fragment::text(", "));
        assert!(matches!(&body[3], Fragment::Emote { .. }));
    }
}
