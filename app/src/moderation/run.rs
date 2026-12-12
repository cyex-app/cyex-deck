//! Runs one mod command (1.49, 1.50) for the acting account: Helix when it has the
//! scopes, else the raw GQL mutation (D25). Bans, timeouts, deletes and role changes stay
//! quiet since EventSub and IRC echo them; the rest get a short local confirmation.

use cyex_moderation::command::{ModCommand, Treatment};
use cyex_moderation::roles::Role;
use cyex_twitch::gql::{self, dashboard as dash};
use cyex_twitch::helix::modes::ModeChange;
use cyex_twitch::helix::moderation as hm;
use cyex_twitch::helix::roles::{self as hr, Role as HRole};
use tauri::AppHandle;

use super::{Actor, codes, http};
use crate::needs::{self, Needs, Route};

/// Looks up a login's user id (for actions that need an id).
async fn user_id(app: &AppHandle, login: &str) -> Result<String, String> {
    gql::profile(&http(app), Some(login), None)
        .await
        .map_err(|e| e.to_string())?
        .map(|p| p.id)
        .ok_or_else(|| format!("No user called {login}."))
}

/// V107-P4 The local line after a delete, like "Pinned." and "Unpinned.". V107-P7 With the
/// message's text when it's known: `Deleted message from cyexbot: “hi there”`.
fn deleted_line(who: Option<&str>, text: Option<&str>) -> String {
    match (who, text.and_then(cyex_chat::model::quote)) {
        (Some(n), Some(q)) => format!("Deleted message from {n}: “{q}”"),
        (Some(n), None) => format!("Deleted a message from {n}."),
        (None, _) => "Deleted a message.".into(),
    }
}

/// Runs a parsed command. `Ok(Some(line))` shows a local confirmation; `Ok(None)` stays
/// quiet (the action echoes over EventSub/IRC).
pub async fn command(app: &AppHandle, account: &str, login: &str, cmd: ModCommand) -> Result<Option<String>, String> {
    let actor = super::actor_for(app, account, login, cmd.needs())?;
    use ModCommand as C;
    match cmd {
        C::Ban { login: who, reason } => ban(app, &actor, &who, None, &reason).await.map(|()| None),
        C::Timeout { login: who, secs, reason } => ban(app, &actor, &who, Some(secs), &reason).await.map(|()| None),
        C::Unban { login: who } => unban(app, &actor, &who).await.map(|()| None),
        C::Delete { msg_id } => {
            let (who, text) = crate::chat::live::deleted_of(app, &msg_id);
            // V107-P7 Marked first: the echo can beat Twitch's answer.
            super::feeds::own_delete(app, &msg_id, true);
            if let Err(e) = delete(app, &actor, Some(&msg_id)).await {
                super::feeds::own_delete(app, &msg_id, false);
                return Err(e);
            }
            // V107 Twitch takes a deleted message's pin down with it (seen 2026/10/19).
            crate::chat::live::message_gone(app, &actor.channel_id, &msg_id);
            // V107-P4 Twitch's CLEARMSG only strikes the line through, so one notice says it.
            // V107-R44 The mod feed's echo ("cyexbot deleted a message from …") is that
            // notice; this line only shows when no echo comes.
            let line = deleted_line(who.as_deref(), text.as_deref());
            super::feeds::own_delete_done(app, &actor.channel, &msg_id, line);
            Ok(None)
        }
        C::Clear => delete(app, &actor, None).await.map(|()| Some("Chat cleared.".into())),
        C::Warn { login: who, reason } => warn(app, &actor, &who, &reason).await.map(|()| None),
        C::Mode(change) => mode(app, &actor, change).await.map(Some),
        C::Treat { login: who, how } => treat(app, &actor, &who, how).await.map(|()| None),
        // V107-R42 Every role change: `roles::apply`.
        C::SetRole { login: who, role: r, on } => {
            let role = if r == HRole::Mod { Role::Mod } else { Role::Vip };
            super::roles::command(app, &actor, &who, role, on).await
        }
        C::SetLead { login: who, on } => super::roles::command(app, &actor, &who, Role::LeadMod, on).await,
        // V111-50 Announce, shoutout and shield: GQL twins from Twitch's own chat commands.
        C::Announce { color, text } => {
            twin(
                &actor,
                async |a, r| cyex_twitch::helix::modes::announce(&http(app), a, r, &text, color).await,
                async |g| dash::commands::announce(&http(app), g, &actor.channel_id, &text, color).await,
            )
            .await?;
            Ok(None)
        }
        C::Shoutout { login: who } => {
            let to = user_id(app, &who).await?;
            // On its own channel the account is the caller too (Twitch's input goes by login).
            twin(
                &actor,
                async |a, r| cyex_twitch::helix::modes::shoutout(&http(app), a, r, &to).await,
                async |g| dash::commands::shoutout(&http(app), g, &actor.channel, &actor.channel, &who).await,
            )
            .await?;
            Ok(Some(format!("Shouted out {who}.")))
        }
        C::Shield(on) => {
            twin(
                &actor,
                async |a, r| hm::set_shield(&http(app), a, r, on).await,
                async |g| dash::commands::set_shield(&http(app), g, &actor.channel_id, on).await,
            )
            .await?;
            // V114-07 The mod view and the stream manager follow at once; the feed's echo names who.
            super::shield::changed(app, &actor.channel_id, on, None);
            Ok(Some(if on { "Shield mode on.".into() } else { "Shield mode off.".into() }))
        }
        C::Pin { msg_id, secs } => pin(app, &actor, &msg_id, secs).await.map(|()| Some("Pinned.".into())),
        C::PinSend { text, secs } => {
            pin_send(app, &actor, &text, secs.unwrap_or(PIN_SEND_SECS)).await?;
            crate::chat::live::pin_changed(app, &actor.channel_id);
            Ok(None)
        }
        C::Unpin => unpin(app, &actor).await.map(|()| Some("Unpinned.".into())),
        C::Raid { login: who } => {
            let to = user_id(app, &who).await?;
            twin(
                &actor,
                async |a, r| hr::raid(&http(app), a, r.broadcaster_id, &to).await,
                async |g| dash::raids::start(&http(app), g, &actor.channel_id, &to).await,
            )
            .await?;
            Ok(Some(format!("Raiding {who}…")))
        }
        C::Unraid => {
            twin(
                &actor,
                async |a, r| hr::unraid(&http(app), a, r.broadcaster_id).await,
                async |g| dash::raids::cancel(&http(app), g, &actor.channel_id).await,
            )
            .await?;
            Ok(Some("Raid canceled.".into()))
        }
        C::Commercial { secs } => {
            let got = twin(
                &actor,
                async |a, r| hr::commercial(&http(app), a, r.broadcaster_id, secs).await,
                async |g| dash::ads::start(&http(app), g, &actor.channel_id, secs).await,
            )
            .await?;
            Ok(Some(format!("Ad started ({got}s).")))
        }
        C::Marker { text } => {
            twin(
                &actor,
                async |a, r| hr::marker(&http(app), a, r.broadcaster_id, &text).await.map(drop),
                async |g| dash::info::marker(&http(app), g, &actor.channel_id, &text).await,
            )
            .await?;
            Ok(Some("Marker added.".into()))
        }
    }
}

/// A Helix mod auth and room, or the line that says the account needs the Twitch sign-in.
/// V111-50 /clear still needs it: Twitch's web client sends /clear over IRC, not GQL.
fn helix_for<'a>(actor: &'a Actor) -> Result<(cyex_twitch::helix::Auth<'a>, cyex_twitch::helix::Room<'a>), String> {
    actor.helix_any().ok_or_else(|| Needs::Helix.into())
}

/// V111-47 Whether the acting account is on its own channel.
fn own_channel(actor: &Actor) -> bool {
    actor.channel_id == actor.account
}

/// V111-47 Runs a command over Helix, or over its GQL twin on the account's own channel when
/// there's no Twitch sign-in or Helix refused the token (`needs::route`). Else says which
/// sign-in is missing. The twins are the Stream manager's calls, plus (V111-50) Twitch's own
/// chat-command mutations in `dash::commands`.
async fn twin<T>(
    actor: &Actor,
    helix: impl AsyncFnOnce(cyex_twitch::helix::Auth<'_>, cyex_twitch::helix::Room<'_>) -> cyex_twitch::Result<T>,
    gql_run: impl AsyncFnOnce(gql::Auth<'_>) -> cyex_twitch::Result<T>,
) -> Result<T, String> {
    let (own, has_h, has_g) = (own_channel(actor), actor.helix_any().is_some(), actor.gql().is_some());
    let mut over_gql = match needs::route(own, has_h, has_g, false) {
        Route::Needs(n) => return Err(n.into()),
        Route::Gql => true,
        Route::Helix => false,
    };
    if !over_gql {
        let (auth, room) = helix_for(actor)?;
        match helix(auth, room).await {
            Ok(v) => return Ok(v),
            Err(e) => {
                over_gql = needs::helix_refused(status_code(&e)) && needs::route(own, has_h, has_g, true) == Route::Gql;
                if !over_gql {
                    return Err(helix_err(e));
                }
            }
        }
    }
    let g = actor.gql().ok_or_else(|| String::from(Needs::Gql))?;
    gql_run(g).await.map_err(|e| crate::streammanager::words::gql(&e))
}

fn helix_err(e: cyex_twitch::Error) -> String {
    codes::helix(status(&e), e.api_message().unwrap_or(""))
}

/// V107-M7 The last ban or timeout counts (`restack`).
async fn ban(app: &AppHandle, actor: &Actor, who: &str, secs: Option<u32>, reason: &str) -> Result<(), String> {
    super::restack::ban(app, actor, who, None, secs, reason).await
}

async fn unban(app: &AppHandle, actor: &Actor, who: &str) -> Result<(), String> {
    if let Some(h) = actor.helix_scoped(app, "moderator:manage:banned_users") {
        let (res, _) = hm::unban(&http(app), h, actor.room(), &target_id(app, who).await?).await;
        return res.map_err(|e| codes::helix_about(status(&e), e.api_message().unwrap_or(""), who));
    }
    if let Some(g) = actor.gql() {
        return refuse(gql::moderation::unban(&http(app), g, &actor.channel_id, who).await, who);
    }
    Err(no_token())
}

async fn delete(app: &AppHandle, actor: &Actor, msg_id: Option<&str>) -> Result<(), String> {
    if let Some(h) = actor.helix_scoped(app, "moderator:manage:chat_messages") {
        return hm::delete(&http(app), h, actor.room(), msg_id)
            .await
            .map_err(|e| codes::helix(status(&e), e.api_message().unwrap_or("")));
    }
    match (actor.gql(), msg_id) {
        (Some(g), Some(id)) => refuse(gql::moderation::delete_message(&http(app), g, &actor.channel_id, id).await, "that message"),
        // V111-47 No GQL operation clears the chat.
        (Some(_), None) => Err(Needs::Helix.into()),
        _ => Err(no_token()),
    }
}

async fn warn(app: &AppHandle, actor: &Actor, who: &str, reason: &str) -> Result<(), String> {
    if let Some(h) = actor.helix_scoped(app, "moderator:manage:warnings") {
        return hm::warn(&http(app), h, actor.room(), &target_id(app, who).await?, reason)
            .await
            .map_err(|e| codes::helix(status(&e), e.api_message().unwrap_or("")));
    }
    if let Some(g) = actor.gql() {
        return refuse(gql::moderation::warn(&http(app), g, &actor.channel_id, who, reason, &[]).await, who);
    }
    Err(no_token())
}

/// V101-34 Helix pins when the account has the scope, GQL otherwise (both GA since 2026/05).
/// V107 A new pin replaces the old one, and every open chat of the channel shows it at once.
async fn pin(app: &AppHandle, actor: &Actor, msg_id: &str, secs: Option<u32>) -> Result<(), String> {
    let res = pin_once(app, actor, msg_id, secs).await;
    if res.is_ok() {
        crate::chat::live::pin_changed(app, &actor.channel_id);
    }
    res
}

async fn pin_once(app: &AppHandle, actor: &Actor, msg_id: &str, secs: Option<u32>) -> Result<(), String> {
    if let Some(h) = actor.helix_scoped(app, "moderator:manage:chat_messages") {
        return helix_pin(&http(app), h, actor, msg_id, secs).await;
    }
    if let Some(g) = actor.gql() {
        return gql_pin(&http(app), g, actor, msg_id, secs).await;
    }
    Err(no_token())
}

/// V107 GQL replaces another message's pin, but pinning the message that is pinned already
/// (a new length, say) fails with "service error" (seen 2026/10/19). Then: take that pin
/// down and pin again. Any other failure stands, so the old pin is never lost to it.
async fn gql_pin(http: &cyex_twitch::Http, g: gql::Auth<'_>, actor: &Actor, msg_id: &str, secs: Option<u32>) -> Result<(), String> {
    let first = gql::moderation::pin(http, g, &actor.channel_id, msg_id, secs).await;
    if matches!(first, Ok(None)) {
        return Ok(());
    }
    let held = gql::pinned(http, &actor.channel_id).await.ok().flatten();
    let Some(pin_id) = repin_over(held.as_ref().map(|p| (p.id.as_str(), p.message_id.as_str())), msg_id) else {
        return refuse(first, "that message");
    };
    refuse(gql::moderation::unpin(http, g, pin_id).await, "that pin")?;
    refuse(gql::moderation::pin(http, g, &actor.channel_id, msg_id, secs).await, "that message")
}

/// V107 After a failed pin: the pin to take down first, when `held` (pin id, message id)
/// is the very message being pinned again.
fn repin_over<'a>(held: Option<(&'a str, &str)>, msg_id: &str) -> Option<&'a str> {
    held.filter(|(pin, msg)| !pin.is_empty() && *msg == msg_id).map(|(pin, _)| pin)
}

/// M11 Twitch's web chat pins for 20 minutes.
const PIN_SEND_SECS: u32 = 1200;

/// M11 Sends a line and pins it: Twitch's own send-and-pin over GQL, else Helix sends it
/// and pins it by the id it gets back. The line itself comes in over IRC like any other.
async fn pin_send(app: &AppHandle, actor: &Actor, text: &str, secs: u32) -> Result<(), String> {
    if text.chars().count() > cyex_chat::irc::write::MAX_MESSAGE_CHARS {
        return Err("That’s over 500 characters.".into());
    }
    // V107-H1a A pinned line is plain text too: no cheer word where Bits are on.
    crate::chat::cheer::plain_ok(app, &actor.channel, text)?;
    // F20 Helix cuts an unknown command word off and sends the rest.
    let text = &crate::chat::typed::escape(text.to_owned());
    let http = http(app);
    if let Some(g) = actor.gql() {
        let pin_id = match gql::moderation::send_pinned(&http, g, &actor.channel_id, text).await {
            Ok(id) => id,
            Err(cyex_twitch::Error::Refused(c)) => return Err(codes::gql(&c, "that message")),
            Err(e) => return Err(e.to_string()),
        };
        return refuse(gql::moderation::update_pin(&http, g, &pin_id, secs).await, "that pin");
    }
    let pins = actor.helix_scoped(app, "moderator:manage:chat_messages").is_some();
    if let Some(h) = actor.helix_scoped(app, "user:write:chat").filter(|_| pins) {
        let room = actor.room();
        let id = match cyex_twitch::helix::send_message(&http, h, room.broadcaster_id, room.moderator_id, text).await {
            Ok(id) => id,
            Err(cyex_twitch::Error::Refused(why)) => return Err(why),
            Err(e) => return Err(helix_err(e)),
        };
        return helix_pin(&http, h, actor, &id, Some(secs)).await;
    }
    Err(no_token())
}

/// V101-34 Takes down the channel's current pin. Helix wants the message's id, GQL the pin's.
async fn unpin(app: &AppHandle, actor: &Actor) -> Result<(), String> {
    let res = unpin_once(app, actor).await;
    if res.is_ok() {
        crate::chat::live::pin_changed(app, &actor.channel_id);
    }
    res
}

/// V107 Helix says 409 when the message is pinned already (Twitch's docs, 2026/10/19; a new
/// length for the same pin, say): take that pin down, then pin again. Only when the pin
/// held is this very message (`repin_over`), so another message's pin is never lost.
async fn helix_pin(http: &cyex_twitch::Http, h: cyex_twitch::helix::Auth<'_>, actor: &Actor, msg_id: &str, secs: Option<u32>) -> Result<(), String> {
    match hm::pin(http, h, actor.room(), msg_id, secs).await {
        Err(e) if pin_taken(&e) => {
            let held = gql::pinned(http, &actor.channel_id).await.ok().flatten();
            if repin_over(held.as_ref().map(|p| (p.id.as_str(), p.message_id.as_str())), msg_id).is_none() {
                return Err(helix_err(e));
            }
            hm::unpin(http, h, actor.room(), msg_id).await.map_err(helix_err)?;
            hm::pin(http, h, actor.room(), msg_id, secs).await.map_err(helix_err)
        }
        res => res.map_err(helix_err),
    }
}

/// V107 Helix's "already pinned" (this message, or so Twitch says).
fn pin_taken(e: &cyex_twitch::Error) -> bool {
    status_code(e) == 409
}

async fn unpin_once(app: &AppHandle, actor: &Actor) -> Result<(), String> {
    let http = http(app);
    let pin = gql::pinned(&http, &actor.channel_id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("Nothing is pinned.")?;
    if let Some(h) = actor.helix_scoped(app, "moderator:manage:chat_messages") {
        return hm::unpin(&http, h, actor.room(), &pin.message_id).await.map_err(helix_err);
    }
    if let Some(g) = actor.gql() {
        return refuse(gql::moderation::unpin(&http, g, &pin.id).await, "that pin");
    }
    Err(no_token())
}

async fn mode(app: &AppHandle, actor: &Actor, change: ModeChange) -> Result<String, String> {
    let name = mode_name(change);
    twin(
        actor,
        async |a, r| cyex_twitch::helix::modes::set_mode(&http(app), a, r, change).await.map(drop),
        async |g| dash::modes::set_mode(&http(app), g, &actor.channel_id, change).await.map(drop),
    )
    .await?;
    Ok(name)
}

async fn treat(app: &AppHandle, actor: &Actor, who: &str, how: Treatment) -> Result<(), String> {
    let target = target_id(app, who).await?;
    let status = match how {
        Treatment::Monitor => Some("ACTIVE_MONITORING"),
        Treatment::Restrict => Some("RESTRICTED"),
        Treatment::None => None,
    };
    let res = if let Some(h) = actor.helix_scoped(app, "moderator:manage:suspicious_users") {
        hm::treat(&http(app), h, actor.room(), &target, status)
            .await
            .map_err(|e| codes::helix(status_code(&e), e.api_message().unwrap_or("")))
    } else if let Some(g) = actor.gql() {
        gql::moderation::treat_low_trust(&http(app), g, &actor.channel_id, &target, status.unwrap_or("NONE"))
            .await
            .map_err(|e| e.to_string())
    } else {
        Err(no_token())
    };
    // V114-10 The suspicious users panel follows our own change without waiting for the feed.
    if res.is_ok() {
        let status = status.map_or("none", |s| if s == "RESTRICTED" { "restricted" } else { "active_monitoring" });
        let user = cyex_eventsub::events::Who { id: target.clone(), login: who.to_ascii_lowercase(), name: who.to_owned() };
        super::low_trust::set(app, &actor.channel_id, Some(&actor.channel), &user, status);
        super::view::watched_changed(app, &actor.channel_id);
    }
    res
}

/// Resolves the target's user id; bans over Helix need the id, not the login.
async fn target_id(app: &AppHandle, who: &str) -> Result<String, String> {
    user_id(app, who).await
}

/// Maps a GQL mutation's `Ok(Some(code))` into a friendly error.
fn refuse(res: cyex_twitch::Result<Option<String>>, who: &str) -> Result<(), String> {
    match res {
        Ok(None) => Ok(()),
        Ok(Some(code)) => Err(codes::gql(&code, who)),
        Err(e) => Err(e.to_string()),
    }
}

fn no_token() -> String {
    "This account can’t moderate. Sign in again in Settings → Accounts.".into()
}

fn status(e: &cyex_twitch::Error) -> u16 {
    status_code(e)
}

fn status_code(e: &cyex_twitch::Error) -> u16 {
    match e {
        cyex_twitch::Error::Api { status, .. } => *status,
        _ => 0,
    }
}

fn mode_name(change: ModeChange) -> String {
    match change {
        ModeChange::Emote(true) => "Emote-only on.",
        ModeChange::Emote(false) => "Emote-only off.",
        ModeChange::Followers(Some(_)) => "Followers-only on.",
        ModeChange::Followers(None) => "Followers-only off.",
        ModeChange::Slow(Some(_)) => "Slow mode on.",
        ModeChange::Slow(None) => "Slow mode off.",
        ModeChange::Subs(true) => "Subscribers-only on.",
        ModeChange::Subs(false) => "Subscribers-only off.",
        ModeChange::Unique(true) => "Unique-chat on.",
        ModeChange::Unique(false) => "Unique-chat off.",
        ModeChange::Delay(_) => "Chat delay changed.",
    }
    .to_owned()
}

#[cfg(test)]
mod tests {
    #[test]
    fn v107_p7_the_delete_line_quotes_the_text() {
        let line = super::deleted_line;
        assert_eq!(line(Some("cyexbot"), Some("p7  1")), "Deleted message from cyexbot: “p7 1”");
        let long = format!("{}b", "a".repeat(50));
        assert_eq!(line(Some("cyexbot"), Some(&long)), format!("Deleted message from cyexbot: “{}…”", "a".repeat(50)));
        // Text unknown or empty, then sender unknown.
        assert_eq!(line(Some("cyexbot"), None), "Deleted a message from cyexbot.");
        assert_eq!(line(Some("cyexbot"), Some(" 
 ")), "Deleted a message from cyexbot.");
        assert_eq!(line(None, Some("hi")), "Deleted a message.");
        assert_eq!(line(None, None), "Deleted a message.");
    }

    use super::*;

    #[test]
    fn only_helix_409_means_already_pinned() {
        let api = |status| cyex_twitch::Error::Api { status, message: String::new() };
        assert!(pin_taken(&api(409)));
        assert!(!pin_taken(&api(400)));
        assert!(!pin_taken(&api(403)));
        assert!(!pin_taken(&cyex_twitch::Error::Refused("CONFLICT".into())));
    }

    #[test]
    fn a_failed_pin_of_the_pinned_message_unpins_it_first() {
        // V107 Same message pinned again (a new length): take its pin down, then pin.
        assert_eq!(repin_over(Some(("pin-1", "msg-a")), "msg-a"), Some("pin-1"));
        // Another message pinned: GQL replaces it itself, so a failure is a real one and the
        // old pin stays up.
        assert_eq!(repin_over(Some(("pin-1", "msg-b")), "msg-a"), None);
        assert_eq!(repin_over(None, "msg-a"), None);
        assert_eq!(repin_over(Some(("", "msg-a")), "msg-a"), None);
    }

    #[test]
    fn helix_409_over_another_pin_keeps_it() {
        // Helix asks the same: a 409 while another message is pinned (or the pin can't be
        // read) shows the 409, nothing gets unpinned.
        assert_eq!(repin_over(Some(("pin-1", "msg-b")), "msg-a"), None);
        assert_eq!(repin_over(None, "msg-a"), None);
        assert!(repin_over(Some(("pin-1", "msg-a")), "msg-a").is_some());
    }
}
