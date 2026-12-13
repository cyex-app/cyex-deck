//! V115-ST11 Messages the app sent and Twitch confirmed (USERSTATE, the relayed own line or
//! a late answer), counted per account, channel and local day with their emotes. Never the
//! text; never history, other apps' lines or refused sends. Off: one atomic read per line
//! that confirmed a send.

use cyex_chat::Room;
use cyex_chat::model::{Fragment, Provider};
use cyex_chat::tokenize::{Emotes, Input, tokenize};
use cyex_settings::Partition;
use cyex_stats::SentEmote;
use cyex_settings::schema::Tabs;
use tauri::{AppHandle, Manager};

use crate::chat::Identity;
use crate::settings::Settings;

/// Confirmed sends of one room, emotes found, text gone.
pub struct Sent {
    channel_id: String,
    messages: Vec<Vec<SentEmote>>,
}

fn provider(p: Provider) -> &'static str {
    match p {
        Provider::Twitch => "twitch",
        Provider::Seventv => "seventv",
        Provider::Bttv => "bttv",
        Provider::Ffz => "ffz",
        Provider::Cyextv => "cyextv",
    }
}

/// The emotes of one sent text, found as the echo finds them.
pub fn emotes_in(text: &str, sender: &str, emotes: &dyn Emotes) -> Vec<SentEmote> {
    let input = Input { text, sender, emotes: "", gifs: "", bits: 0 };
    tokenize(&input, &[], emotes)
        .body
        .into_iter()
        .filter_map(|f| match f {
            Fragment::Emote { provider: p, id, name, look, .. } => {
                Some(SentEmote::new(provider(p), &id, &name, look.animated == Some(true)))
            }
            _ => None,
        })
        .collect()
}

/// Inside the room lock: drains the room's confirmed sends; tokenizes only while counting.
pub fn confirmed(app: &AppHandle, room: &mut Room, emotes: &dyn Emotes) -> Option<Sent> {
    let texts = room.take_confirmed();
    if texts.is_empty() || !super::chat_on(app) {
        return None;
    }
    let channel_id = room.state.channel_id.clone().filter(|c| !c.is_empty())?;
    let sender = room.me().map_or("", |m| m.user_id.as_str());
    let messages = texts.iter().map(|t| emotes_in(t, sender, emotes)).collect();
    Some(Sent { channel_id, messages })
}

/// V115-ST20 The channel's display name as a tab knows it; empty when no tab shows it.
fn display_name(app: &AppHandle, channel_id: &str) -> String {
    let tabs: Tabs = app.state::<Settings>().read(Partition::Tabs);
    tabs.tiles().find(|t| t.channel.id == channel_id).map(|t| t.channel.name.clone()).unwrap_or_default()
}

/// V115-ST27 The channel's picture from the tabs' last live check (already in memory, nothing
/// asked); `None` when no tab has it.
fn avatar(app: &AppHandle, channel_id: &str) -> Option<String> {
    crate::tabs::live::snapshot(app).into_iter().find(|c| c.id == channel_id).and_then(|c| c.avatar).filter(|a| !a.is_empty())
}

/// After the room lock: counts them for the account, unless the channel isn't counted.
pub fn sent(app: &AppHandle, identity: &Identity, login: &str, sent: Sent) {
    let Identity::Account(account) = identity else { return };
    let s = super::settings(app);
    if !s.enabled || !s.chat || s.excludes(Some(&sent.channel_id), login) {
        return;
    }
    let (app, account, login) = (app.clone(), account.clone(), login.to_owned());
    tauri::async_runtime::spawn_blocking(move || {
        let name = display_name(&app, &sent.channel_id);
        let picture = avatar(&app, &sent.channel_id);
        // Checked again under the store's lock: turned off meanwhile, nothing is made or kept.
        let reached = super::counting(
            &app,
            |s| s.chat && !s.excludes(Some(&sent.channel_id), login.as_str()),
            |store, _| {
                // Named first, so a milestone this send crosses reads the name.
                store.chat_channel(&sent.channel_id, &login, &name, picture.as_deref());
                sent.messages.iter().flat_map(|emotes| store.chat_sent(&account, &sent.channel_id, emotes).reached).collect::<Vec<_>>()
            },
        );
        let Some(reached) = reached else { return };
        super::changed(&app);
        super::plan_flush(&app);
        super::cards::reached(&app, reached);
    });
}
