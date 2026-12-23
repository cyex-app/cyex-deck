//! The app's own chat commands. Chatty's `/chain`, `/foreach`, `/runin`, `/timer` (S3),
//! `/set var`, `/echo`; viewer tools (`/user`, `/logs`, `/block`, `/hideuser` C28,
//! `/mutepings` C27, `/tl` and `/translate` C17, `/vote` C4, `/search` F1); `/me` and
//! everything else go on to Twitch or say why not.

use cyex_chat::commands::chain::{split_chain, split_foreach};
use cyex_chat::commands::taint;
use cyex_chat::model::{ModRole, NoticeKind, Provider};
use cyex_moderation::command::Need;
use cyex_settings::Partition;
use cyex_settings::schema::{Commands, HiddenUser, Highlights, MAX_NEVER};
use cyex_twitch::blocks::BlockedUser;
use cyex_twitch::gql;
use tauri::{AppHandle, Manager};

use super::emote_route::Service;
use super::{Place, UiAction, fill, guard, line, local, params, send};
use crate::settings::Settings;

/// Twitch's mod and broadcaster commands; they come with the mod tools (phase 10).
pub(super) const MOD_COMMANDS: &[&str] = &[
    "ban",
    "unban",
    "timeout",
    "untimeout",
    "delete",
    "clear",
    "mod",
    "unmod",
    "vip",
    "unvip",
    "slow",
    "slowoff",
    "followers",
    "followersoff",
    "subscribers",
    "subscribersoff",
    "emoteonly",
    "emoteonlyoff",
    "uniquechat",
    "uniquechatoff",
    "announce",
    "raid",
    "unraid",
    "marker",
    "commercial",
    "shoutout",
    "warn",
    "pin",
    "unpin",
    "shield",
    "shieldoff",
    "nuke",
    "monitor",
    "restrict",
    "unmonitor",
    "unrestrict",
    // V110-N13 They open a panel; the role check is a mod's.
    "poll",
    "prediction",
];

pub async fn run(
    app: &AppHandle,
    place: &Place,
    name: &str,
    args: &str,
    text: &str,
    reply_to: Option<String>,
    depth: u32,
) -> Result<Option<UiAction>, String> {
    let done = Ok(None);
    match name {
        "me" => send(app, place, text, reply_to).await.map(|()| None),
        "echo" => {
            local(app, &place.key, NoticeKind::Info, args);
            done
        }
        "help" | "commands" => {
            local(app, &place.key, NoticeKind::Info, &super::registry::help_line());
            done
        }
        // V1051-04
        "combo" | "paint" | "badge" => super::cosmetics::run(app, place, name, args).await,
        // I106-3 V111-03 V112-24 The emote commands, for 7TV and cyex.tv: the emote word decides.
        _ if super::emote_route::VERBS.contains(&name) => match emote_route(app, place, name, args)? {
            Service::SevenTv => super::seventv_edit::run(app, place, name, args).await,
            // V112-23 Coming soon: one line, nothing asked.
            Service::Cyextv if !cyex_core::CYEXTV_READY => Err(crate::cyextv::SOON.into()),
            Service::Cyextv => super::cyextv_edit::run(app, place, name, args).await,
        },
        "set" => set_var(app, args).map(|()| None),
        // V110-C69 The same line up to 100 times, as fast as Twitch takes it.
        // V110-F99 A guarded line hands the text over with its marks (`guard::args`): the count and
        // the checks read it plain, `guard::spam` reads the marks.
        "spam" => match super::spam::parse(&if place.guarded() { guard::plain(args) } else { args.to_owned() })? {
            // V110-F46 A stop with nothing running says so.
            super::spam::Spam::Stop if super::spam::stop(&place.key) => done,
            super::spam::Spam::Stop => Err("Nothing to stop.".into()),
            super::spam::Spam::Run { count, text } => {
                // Claimed here, so a stop right after finds it.
                let claim = super::spam::begin(&place.key)?;
                // V110-F94 Someone's message in it stays text to Twitch too (".ban x").
                let text = if place.guarded() { guard::spam(guard::after_first_word(args)) } else { text };
                // Off the caller: a long run doesn't hold the box or a chain.
                let (app, place) = (app.clone(), place.clone());
                tauri::async_runtime::spawn(async move {
                    if let Err(e) = super::spam::run(&app, &place, claim, count, &text).await {
                        local(&app, &place.key, NoticeKind::Error, &e);
                    }
                });
                done
            }
        },
        "chain" => {
            for (i, part) in capped(split_chain(args))?.into_iter().enumerate() {
                gap(i).await;
                line(app, place, &part, None, true, depth + 1).await?;
            }
            done
        }
        "foreach" => {
            let (items, command) = split_foreach(args).ok_or("Usage: /foreach a b c > /command $1")?;
            // V110-F87 The command is filled in again for each item.
            if place.guarded() {
                guard::own(&command, guard::LOOP)?;
            }
            for (i, item) in capped(items)?.into_iter().enumerate() {
                gap(i).await;
                let item = if place.guarded() { guard::plain(&item) } else { item };
                let p = params(app, place, &item);
                if let Some(filled) = fill(app, place, &command, p).await? {
                    line(app, place, &filled, None, true, depth + 1).await?;
                }
            }
            done
        }
        "runin" => {
            let (chan, command) = args
                .split_once(char::is_whitespace)
                .ok_or("Usage: /runin channel /command")?;
            // V110-F87 The marks stay on `command`, off the channel.
            let chan = if place.guarded() { guard::plain(chan) } else { chan.to_owned() };
            let chan = chan.trim_start_matches('#').to_ascii_lowercase();
            let key = super::super::room_for(app, &place.key.0, &chan)
                .ok_or_else(|| format!("Not in {chan}’s chat."))?;
            let there = Place {
                view: None,
                key,
                automation: place.automation,
                ui: false,
                plugins: place.plugins.clone(),
                taint: place.taint,
                menu: place.menu.clone(),
                held: None,
            };
            line(app, &there, command, None, true, depth + 1).await
        }
        "timer" => super::timers::command(app, place, args).map(|()| None),
        "user" | "usercard" => {
            let login = login_arg(args)?;
            crate::windows::open_usercard(app, place.channel(), &login).map_err(|e| e.to_string())?;
            done
        }
        // V111-56 Chatterino's /follow, /unfollow, /namehistory and /copy, so its commands run here.
        "follow" | "unfollow" => {
            let login = login_arg(args)?;
            let account = place.account().ok_or("Sign in to follow.")?.to_owned();
            let id = user_id(app, &login).await?;
            let on = name == "follow";
            crate::tabs::follow::set(app, &id, &account, on)
                .await
                .map_err(|e| format!("Couldn’t {name}: {e}"))?;
            let text = if on { format!("You follow {login} now.") } else { format!("You unfollowed {login}.") };
            local(app, &place.key, NoticeKind::Info, &text);
            done
        }
        "namehistory" => {
            let login = login_arg(args)?;
            let id = user_id(app, &login).await?;
            let names = crate::chat::usercard::name_history(app, &id).await?;
            local(app, &place.key, NoticeKind::Info, &names_line(&login, &names));
            done
        }
        "copy" => {
            let text = args.trim();
            if text.is_empty() {
                return Err("Nothing to copy.".into());
            }
            // The chat view copies it; a usercard button or a timer has no window to ask.
            if !place.ui {
                return Err("/copy only works in a chat.".into());
            }
            Ok(Some(UiAction::Copy { text: text.to_owned() }))
        }
        "logs" => {
            // V108-N17 Also the "Open in logs" menu entry; the page needs a user, so no name says who.
            let login = login_arg(args)?;
            crate::commands::system::open_allowed(app, cyex_twitch::logs::page_url(place.channel(), &login))?;
            done
        }
        "block" | "unblock" => {
            let login = login_arg(args)?;
            block(app, place, &login, name == "block").await?;
            let verb = if name == "block" { "blocked" } else { "unblocked" };
            local(app, &place.key, NoticeKind::Info, &format!("You {verb} {login}."));
            done
        }
        "hideuser" | "unhideuser" => {
            let login = login_arg(args)?;
            // V108-N07 `/hideuser name here` hides them in this chat only.
            let here = args.split_whitespace().nth(1).is_some_and(|w| w.eq_ignore_ascii_case("here"));
            let scope = here.then(|| place.channel().to_owned());
            hide(app, &login, scope.as_deref(), name == "hideuser", place.channel()).await?;
            let what = if name == "hideuser" {
                if here {
                    "is hidden in this chat now. /unhideuser brings them back."
                } else {
                    "is hidden now. /unhideuser brings them back."
                }
            } else {
                "shows again."
            };
            local(app, &place.key, NoticeKind::Info, &format!("{login} {what}"));
            done
        }
        // V118-30
        "ignorehighlights" => {
            let login = login_arg(args)?;
            let what = if ignore_highlights(app, &login).await? {
                "are ignored now. Run it again to allow them."
            } else {
                "are allowed again."
            };
            local(app, &place.key, NoticeKind::Info, &format!("{login}’s highlights {what}"));
            done
        }
        "mutepings" => {
            let muted = toggle_muted(app, place.channel())?;
            let what = if muted {
                "won’t play sounds or flash now."
            } else {
                "plays sounds and flashes again."
            };
            local(app, &place.key, NoticeKind::Info, &format!("This chat {what}"));
            done
        }
        "tl" => {
            let (lang, rest) = args
                .split_once(char::is_whitespace)
                .ok_or("Usage: /tl de your message")?;
            let out = translate_one(app, rest.trim(), lang).await?;
            // V110-F99 A translation of someone's message is still their text: "/ban x" stays text.
            let out = guard::sent(place.guarded(), out);
            send(app, place, &out, reply_to).await.map(|()| None)
        }
        "translate" => {
            if args.is_empty() {
                return Err("Usage: /translate text".into());
            }
            let to = super::super::translate::target(app);
            let out = translate_one(app, args, &to).await?;
            local(app, &place.key, NoticeKind::Info, &out);
            done
        }
        "vote" => {
            let n: usize = args.trim().parse().map_err(|_| "Usage: /vote 1")?;
            super::super::votes::vote_index(app, place, n)
                .await
                .map(|()| None)
        }
        "search" => Ok(Some(UiAction::Search {
            query: args.to_owned(),
        })),
        "popout" => Ok(Some(UiAction::Popout)),
        // V116-SG2 The Subscribe and Gift pop-up; the chat view reads the rest of the line.
        "subscribe" | "sub" | "gift" => {
            let account = place.account().ok_or("Sign in to subscribe.")?;
            if !crate::subs::shop::twitch_sign_in(app, account) {
                return Err("Needs Sign in with Twitch on this account.".into());
            }
            if !place.ui {
                return Err(format!("/{name} opens a pop-up. Type it in a chat."));
            }
            let gift = name == "gift";
            let channel = match args.split_whitespace().next() {
                Some(word) if !gift => login_arg(word)?,
                _ => place.channel().to_owned(),
            };
            if !crate::subs::shop::sells(app, &channel).await.unwrap_or(true) {
                return Err("This channel doesn’t have subs.".into());
            }
            Ok(Some(UiAction::Shop { gift, channel, args: if gift { args.trim().to_owned() } else { String::new() } }))
        }
        // V114-41
        "settheme" => {
            let said = super::settheme::run(app, args)?;
            local(app, &place.key, NoticeKind::Info, &format!("Theme: {said}."));
            done
        }
        // V108-C26 The roles pop-up. V108-C27 In any chat, signed in or not; a run without
        // a window (chains, timers, automations) gets the list as a line.
        "mods" | "vips" | "roles" => {
            let role = match name {
                "mods" => Some(cyex_moderation::roles::Role::Mod),
                "vips" => Some(cyex_moderation::roles::Role::Vip),
                _ => None,
            };
            // V110-C67 `/roles forsen`: another channel, tabbed or not.
            let channel = roles_channel(args)?;
            if place.ui {
                return Ok(Some(UiAction::Roles { role, channel }));
            }
            use crate::moderation::roles::manager;
            let target = channel.as_deref().unwrap_or(place.channel());
            let l = manager::listing(app, place.account(), target).await?;
            local(app, &place.key, NoticeKind::Info, &manager::line(&l, role));
            done
        }
        // V1051-03 Needs an account; the pop-up itself is in the window.
        "cosmetics" => {
            if place.account().is_none() {
                local(app, &place.key, NoticeKind::Info, "Sign in to pick a 7TV paint and badge.");
                return Ok(None);
            }
            Ok(Some(UiAction::Cosmetics))
        }
        "color" => {
            let account = place.account().ok_or("Sign in to set a color.")?;
            super::super::identity::set_color(app, account, args.trim()).await?;
            local(app, &place.key, NoticeKind::Info, "Name color changed.");
            done
        }
        // 1.26 Whispers go out from the default account, like the whispers view.
        "w" | "whisper" => {
            let (to, text) = args.trim().split_once(' ').ok_or("Usage: /w name message")?;
            whisper(app, place, to, text).await
        }
        "r" => {
            let to = crate::whispers::reply_target(app).ok_or("Nobody has whispered you yet.")?;
            whisper(app, place, &to, args).await
        }
        // V110-N13 The poll or prediction panel for this chat's channel, question filled in.
        "poll" | "prediction" => {
            let account = place.account().ok_or("Sign in with a moderator account to use that.")?;
            crate::moderation::actor(app, account, place.channel())?;
            if !place.ui {
                return Err(format!("/{name} opens a panel. Type it in a chat."));
            }
            Ok(Some(vote_panel(name, args)))
        }
        "nuke" => {
            let account = place.account().ok_or("Sign in to use /nuke.")?.to_owned();
            crate::moderation::nuke::run(app, &account, place.channel(), args).await?;
            done
        }
        _ if is_mod_command(name) => run_mod(app, place, name, args).await,
        _ => Err(format!("Unknown command /{name}. /help lists them.")),
    }
}

/// V110-N13 `/poll [question]` or `/prediction [question]` as the panel to open.
fn vote_panel(name: &str, args: &str) -> UiAction {
    let question = args.trim().to_owned();
    if name == "poll" {
        UiAction::Poll { question }
    } else {
        UiAction::Prediction { question }
    }
}

/// V107-N10c Most parts a `/chain` or items a `/foreach` runs. Each can be a ban, a whisper or
/// a Helix call, so a pasted list of thousands stays well inside Twitch's limits.
const MAX_STEPS: usize = 50;
/// V107-N10c Wait between two steps: at most 4 a second, nested loops included (they wait in turn).
const STEP_GAP: std::time::Duration = std::time::Duration::from_millis(250);

fn capped<T>(steps: Vec<T>) -> Result<Vec<T>, String> {
    if steps.len() > MAX_STEPS {
        return Err(format!("That’s {} steps. {MAX_STEPS} at most.", steps.len()));
    }
    Ok(steps)
}

async fn gap(step: usize) {
    if step > 0 {
        tokio::time::sleep(STEP_GAP).await;
    }
}

/// Sends a whisper; with inline whispers off, a short note says it went.
async fn whisper(app: &AppHandle, place: &Place, to: &str, text: &str) -> Result<Option<UiAction>, String> {
    crate::whispers::send(app, to, text).await?;
    let n: cyex_settings::schema::Notifications = app.state::<Settings>().read(Partition::Notifications);
    if !n.whispers.inline {
        local(app, &place.key, NoticeKind::Info, &format!("Whisper sent to {}.", to.trim_start_matches('@')));
    }
    Ok(None)
}

/// The app's own commands, which plugins can't take over (S5).
pub(super) const OWN: &[&str] = &[
    "me", "echo", "help", "commands", "set", "chain", "foreach", "runin", "timer", "user", "usercard", "logs",
    "block", "unblock", "hideuser", "unhideuser", "ignorehighlights", "mutepings", "tl", "translate", "vote", "search", "popout",
    "color", "cosmetics", "w", "whisper", "r", "nuke",
    // V108-C27
    "mods", "vips", "roles",
    // V1051-04
    "combo", "paint", "badge",
    // I106-3
    "add", "remove", "rename",
    // V111-03
    "steal", "yoink", "whoadded",
    // V110-C69
    "spam",
    // V110-N13
    "poll", "prediction",
    // V111-56
    "follow", "unfollow", "namehistory", "copy",
    // V114-41
    "settheme",
    // V116-SG2
    "subscribe", "sub", "gift",
];

/// V107-Mb The app’s commands that never write to Twitch or 7TV: they show, open or change
/// something here. `/chain`, `/foreach` and `/runin` check each line they run instead.
/// `/timer` is not here: its line runs later, outside this check.
const LOCAL: &[&str] = &[
    "echo", "help", "commands", "set", "chain", "foreach", "runin", "user", "usercard", "logs", "hideuser",
    "unhideuser", "ignorehighlights", "mutepings", "translate", "search", "popout", "cosmetics", "mods", "vips", "roles",
    // V110-N13
    "poll", "prediction",
    // V111-03 Reads the set only.
    "whoadded",
    // V111-56 Reads the logs; copies here.
    "namehistory", "copy",
    // V114-41
    "settheme",
    // V116-SG2 They only open the pop-up; paying is on Twitch's page.
    "subscribe", "sub", "gift",
];

/// V107-Mb A built-in that writes to Twitch (or 7TV) as the account: anything not [`LOCAL`],
/// Twitch's mod commands and unknown names included.
pub(super) fn writes(name: &str) -> bool {
    !LOCAL.contains(&name)
}

/// V110-A42 An automation's response that only answers here (`/echo` and the other
/// [`LOCAL`] commands): it never reaches IRC, so it doesn't count against the automation
/// limit. `/chain`, `/foreach` and `/runin` run other lines, so they don't count as local.
pub fn local_only(response: &str) -> bool {
    let Some(rest) = response.trim_start().strip_prefix('/') else { return false };
    let name = rest.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
    LOCAL.contains(&name.as_str()) && !matches!(name.as_str(), "chain" | "foreach" | "runin")
}

/// S5 Names plugins can't register: the app's commands and Twitch's.
pub fn reserved(name: &str) -> bool {
    OWN.contains(&name) || is_mod_command(name)
}

/// Twitch's own mod and broadcaster commands (1.49, 1.50), run through `moderation`.
fn is_mod_command(name: &str) -> bool {
    cyex_moderation::command::NAMES.contains(&name) || MOD_COMMANDS.contains(&name)
}

/// V1041-01 The app's commands that send or act as the chat's account.
pub(super) const SIGNED_IN: &[&str] = &["me", "tl", "vote", "color", "cosmetics", "block", "unblock", "w", "whisper", "r",
    // V1051-04
    "combo", "paint", "badge",
    // I106-3
    "add", "remove", "rename",
    // V111-03
    "steal", "yoink",
    // V110-C69
    "spam",
    // V111-56
    "follow", "unfollow",
    // V116-SG2
    "subscribe", "sub", "gift",
];

/// V112-24 Which service an emote command goes to: by the id or link, else by whose set in that
/// chat.s channel has the name (the sets open chats hold; no network).
fn emote_route(app: &AppHandle, place: &Place, name: &str, args: &str) -> Result<Service, String> {
    super::emote_route::route(name, args, place.channel(), cyex_core::CYEXTV_READY, |s, login, word| {
        let provider = match s {
            Service::SevenTv => Provider::Seventv,
            Service::Cyextv => Provider::Cyextv,
        };
        crate::emotes::edit::loaded_channel_set(app, login, provider)
            .is_some_and(|set| set.iter().any(|e| e.name.eq_ignore_ascii_case(word)))
    })
}

/// V1041-01 Who may run a built-in (1.57): Twitch's mod commands as they parse, `/nuke` any
/// mod, the rest anyone.
pub(super) fn need(name: &str) -> Option<Need> {
    cyex_moderation::command::need(name).or_else(|| is_mod_command(name).then_some(Need::Mod))
}

/// V1041-01 The app's and Twitch's commands a chat can use, for Tab completion: mod-only
/// ones where the role allows (`Need::allows`, V102-21), none that send in an anonymous
/// chat. Sorted, no `/`.
pub fn usable(role: Option<ModRole>, signed_in: bool) -> Vec<&'static str> {
    let mut names: Vec<&'static str> = OWN
        .iter()
        .chain(MOD_COMMANDS)
        .chain(cyex_moderation::command::NAMES)
        .copied()
        .filter(|n| need(n).is_none_or(|it| it.allows(role)) && (signed_in || !SIGNED_IN.contains(n)))
        .collect();
    names.sort_unstable();
    names.dedup();
    names
}

async fn run_mod(app: &AppHandle, place: &Place, name: &str, args: &str) -> Result<Option<UiAction>, String> {
    let account = place.account().ok_or("Sign in with a moderator account to use that.")?.to_owned();
    let Some(parsed) = cyex_moderation::command::parse(name, args) else {
        return Err(format!("/{name} isn’t supported yet."));
    };
    let cmd = parsed?;
    // V111-16 The person the reply names opens their usercard.
    let named = cmd.clone();
    match crate::moderation::run::command(app, &account, place.channel(), cmd).await {
        Ok(Some(line)) => crate::chat::local_linked(app, &place.key, NoticeKind::Info, &line, named.named_in(&line)),
        Ok(None) => {}
        Err(e) => {
            // V111-49 The input still flashes the error; a grey line in the room keeps it.
            if let Some(links) = error_links(&named, &e) {
                crate::chat::local_linked(app, &place.key, NoticeKind::Error, &e, links);
            }
            return Err(e);
        }
    }
    Ok(None)
}

/// V111-49 Whether a failed mod command also gets a local line, and the names in it that
/// open a usercard. None for the two missing-sign-in texts: those stay in the input
/// (V111-47, it shows the Add button).
fn error_links(cmd: &cyex_moderation::command::ModCommand, err: &str) -> Option<Vec<cyex_chat::model::NoticeUser>> {
    if err == crate::needs::NEEDS_HELIX || err == crate::needs::NEEDS_GQL {
        return None;
    }
    Some(cmd.named_in(err))
}

/// The name after `/user`, `/logs`, `/block` and the like: `@Name`, `name` or `name,`,
/// checked like the mod commands' (V102-10).
fn login_arg(args: &str) -> Result<String, String> {
    match args.split_whitespace().next() {
        None => Err("Say who: a name after the command.".into()),
        Some(word) => cyex_moderation::command::login(word).ok_or_else(|| format!("{word} isn’t a Twitch name.")),
    }
}

/// `/set var key value`; an empty value removes the key.
fn set_var(app: &AppHandle, args: &str) -> Result<(), String> {
    // V110-F94 Marks only come with a guarded line (`guard::args`): what it stores from
    // someone's message is kept flagged, so no command of yours runs it later (`AppHost::get`).
    let foreign = taint::has(args);
    let args = &guard::plain(args);
    let mut words = args.splitn(3, ' ');
    if words.next() != Some("var") {
        return Err("Only /set var key value works.".into());
    }
    let key = words
        .next()
        .filter(|k| !k.is_empty())
        .ok_or("Usage: /set var key value")?
        .to_owned();
    let value = words.next().unwrap_or("");
    let value = if foreign && !value.is_empty() { taint::flag(value) } else { value.to_owned() };
    app.state::<Settings>()
        .update::<Commands>(app, Partition::Commands, |c| {
            if value.is_empty() {
                c.vars.remove(&key).is_some()
            } else {
                c.vars.insert(key, value.clone()).as_deref() != Some(value.as_str())
            }
        })
}

/// V111-56 `/namehistory`'s line: "Names of bob: rob (2021/03/04), bob (2023/01/02)."
fn names_line(login: &str, names: &[cyex_twitch::logs::NameChange]) -> String {
    if names.is_empty() {
        return format!("No past names known for {login}.");
    }
    let list: Vec<String> = names
        .iter()
        .map(|n| match n.first_seen.get(..10) {
            Some(day) if day.as_bytes().get(4) == Some(&b'-') => format!("{} ({})", n.login, day.replace('-', "/")),
            _ => n.login.clone(),
        })
        .collect();
    format!("Names of {login}: {}.", list.join(", "))
}

async fn user_id(app: &AppHandle, login: &str) -> Result<String, String> {
    profile(app, login).await.map(|p| p.id)
}

async fn profile(app: &AppHandle, login: &str) -> Result<gql::Profile, String> {
    gql::profile(&super::super::usercard::http(app), Some(login), None)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("No user called {login}."))
}

/// F2 Blocks or unblocks on Twitch as the chat's account.
async fn block(app: &AppHandle, place: &Place, login: &str, on: bool) -> Result<(), String> {
    let account = place.account().ok_or("Sign in to block people.")?.to_owned();
    block_user(app, &account, login, on).await
}

/// F2 Blocks or unblocks `login` for `account`; also used by whispers (1.26).
pub async fn block_user(app: &AppHandle, account: &str, login: &str, on: bool) -> Result<(), String> {
    let p = profile(app, login).await?;
    let user = BlockedUser { id: p.id, login: p.login, name: p.display_name };
    super::super::blocks::set(app, account, &user, on).await
}

/// V118-30 `/ignorehighlights`: on or off the "Ignored highlights" list. Returns whether they're
/// ignored now. Coming off needs no lookup.
async fn ignore_highlights(app: &AppHandle, login: &str) -> Result<bool, String> {
    let settings = app.state::<Settings>();
    let listed = |h: &Highlights| h.never.iter().any(|l| l == login);
    let h: Highlights = settings.read(Partition::Highlights);
    if listed(&h) {
        settings.update::<Highlights>(app, Partition::Highlights, |h| {
            h.never.retain(|l| l != login);
            true
        })?;
        return Ok(false);
    }
    if h.never.len() >= MAX_NEVER {
        return Err(format!("{MAX_NEVER} people at most. Allow someone again first."));
    }
    let id = user_id(app, login).await?;
    settings.update::<Highlights>(app, Partition::Highlights, |h| {
        if listed(h) {
            return false;
        }
        h.never.push(login.to_owned());
        h.never_ids.insert(login.to_owned(), id);
        true
    })?;
    Ok(true)
}

/// C28 Hidden only in this app, not on Twitch. V108-N07 `scope` is the one chat they're
/// hidden in; `None` hides them everywhere. Showing them again clears everywhere and the
/// entry of `channel` (the chat the command ran in), other chats' entries stay.
async fn hide(app: &AppHandle, login: &str, scope: Option<&str>, on: bool, channel: &str) -> Result<(), String> {
    let id = user_id(app, login).await?;
    app.state::<Settings>()
        .update::<Highlights>(app, Partition::Highlights, |h| {
            if on {
                let scope = scope.unwrap_or_default();
                if h.hidden_users.iter().any(|u| u.id == id && (u.channel.is_empty() || u.channel == scope)) {
                    return false;
                }
                h.hidden_users.push(HiddenUser {
                    id,
                    login: login.to_owned(),
                    channel: scope.to_owned(),
                });
                true
            } else {
                let before = h.hidden_users.len();
                h.hidden_users.retain(|u| u.id != id || !(u.channel.is_empty() || u.channel == channel));
                h.hidden_users.len() != before
            }
        })
}

/// C27 Returns whether the chat is muted now.
fn toggle_muted(app: &AppHandle, channel: &str) -> Result<bool, String> {
    let mut muted = false;
    app.state::<Settings>()
        .update::<Highlights>(app, Partition::Highlights, |h| {
            if let Some(i) = h.muted.iter().position(|c| c == channel) {
                h.muted.remove(i);
            } else {
                h.muted.push(channel.to_owned());
                muted = true;
            }
            true
        })?;
    Ok(muted)
}

async fn translate_one(app: &AppHandle, text: &str, to: &str) -> Result<String, String> {
    let http = app.state::<crate::auth::Auth>().http.clone();
    let out = cyex_twitch::translate::translate(&http, &[text.to_owned()], to)
        .await
        .map_err(|_| "Translation isn’t working right now.".to_owned())?;
    out.into_iter()
        .next()
        .map(|t| t.text)
        .ok_or_else(|| "Nothing came back.".into())
}

/// V110-C67 The channel after `/mods`, `/vips` or `/roles`: `forsen`, `@forsen` or
/// `#forsen`, any case. None when nothing follows.
fn roles_channel(args: &str) -> Result<Option<String>, String> {
    let Some(word) = args.split_whitespace().next() else { return Ok(None) };
    let login = word.trim_start_matches(['@', '#']).to_ascii_lowercase();
    let ok = (1..=25).contains(&login.len()) && login.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    if ok { Ok(Some(login)) } else { Err(format!("{word} isn’t a channel name.")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v111_56_name_history_line() {
        let n = |login: &str, at: &str| cyex_twitch::logs::NameChange {
            login: login.into(),
            first_seen: at.into(),
            last_seen: at.into(),
        };
        assert_eq!(names_line("bob", &[]), "No past names known for bob.");
        assert_eq!(
            names_line("bob", &[n("rob", "2021-03-04T10:00:00Z"), n("bob", "x")]),
            "Names of bob: rob (2021/03/04), bob."
        );
    }

    #[test]
    fn v111_49_failed_mod_commands_get_a_line_naming_the_target() {
        let ban = cyex_moderation::command::parse("ban", "@Spammer spam").unwrap().unwrap();
        let links = error_links(&ban, "Spammer is already banned.").expect("a line");
        assert_eq!((links.len(), links[0].login.as_str()), (1, "spammer"));
        // No name in the text: still a line, nothing to click.
        assert!(error_links(&ban, "You can’t do that here.").unwrap().is_empty());
        // The sign-in texts stay in the input.
        assert!(error_links(&ban, crate::needs::NEEDS_HELIX).is_none());
        assert!(error_links(&ban, crate::needs::NEEDS_GQL).is_none());
    }

    #[test]
    fn roles_takes_an_optional_channel() {
        // V110-C67
        assert_eq!(roles_channel(""), Ok(None));
        assert_eq!(roles_channel("  "), Ok(None));
        assert_eq!(roles_channel("forsen"), Ok(Some("forsen".into())));
        assert_eq!(roles_channel("@Forsen extra"), Ok(Some("forsen".into())));
        assert_eq!(roles_channel("#x_y_1"), Ok(Some("x_y_1".into())));
        assert!(roles_channel("not-a-name").is_err());
        assert!(roles_channel(&"a".repeat(26)).is_err());
    }

    #[test]
    fn chain_and_foreach_are_capped() {
        // V107-N10c
        assert_eq!(capped(vec![1; MAX_STEPS]).unwrap().len(), MAX_STEPS);
        assert_eq!(capped(vec![1; MAX_STEPS + 1]).unwrap_err(), "That’s 51 steps. 50 at most.");
    }

    #[test]
    fn user_takes_one_twitch_name() {
        // V102-10 `/user <name>` opens that name's card in this chat.
        assert_eq!(login_arg("@SomeOne").unwrap(), "someone");
        assert_eq!(login_arg("  foo_bar,  extra words").unwrap(), "foo_bar");
        assert!(login_arg("").unwrap_err().starts_with("Say who"));
        // Nothing that would break the card's window route.
        assert!(login_arg("a/b").is_err());
        assert!(login_arg("ünïcode").is_err());
    }

    #[test]
    fn plugin_output_writes_only_through_the_gate() {
        // V107-Mb Local ones run for any plugin; whatever reaches Twitch or 7TV needs SendMessages.
        for name in ["echo", "help", "user", "search", "popout", "chain", "foreach", "runin", "hideuser", "ignorehighlights"] {
            assert!(!writes(name), "{name}");
        }
        for name in ["me", "ban", "timeout", "unban", "w", "whisper", "r", "timer", "nuke", "tl", "vote", "color", "block", "add", "paint", "raid", "nosuch"] {
            assert!(writes(name), "{name}");
        }
        assert!(LOCAL.iter().all(|n| OWN.contains(n)));
    }

    #[test]
    fn v110_a42_only_local_answers_skip_the_automation_limit() {
        for r in ["/echo hi", "  /ECHO hi $(user)", "/help", "/set var a b", "/user $1"] {
            assert!(local_only(r), "{r}");
        }
        // Chat lines, Twitch actions and commands that run other lines count.
        for r in ["hello", "/me waves", "/ban x", "/chain /echo a | /me b", "/foreach a b > /echo $1", "/runin chan /me x", "/timer 5m /me x", "/nosuch", "", "/"] {
            assert!(!local_only(r), "{r}");
        }    }

    #[test]
    fn v110_n13_poll_and_prediction_open_a_panel_for_mods() {
        assert!(matches!(vote_panel("poll", "  Best map? "), UiAction::Poll { question } if question == "Best map?"));
        assert!(matches!(vote_panel("prediction", ""), UiAction::Prediction { question } if question.is_empty()));
        for name in ["poll", "prediction"] {
            assert!(!writes(name) && reserved(name), "{name}");
            assert_eq!(need(name), Some(Need::Mod), "{name}");
        }
        assert!(usable(Some(ModRole::Moderator), true).contains(&"poll"));
        assert!(!usable(None, true).contains(&"prediction"));
    }

    #[test]
    fn mod_commands_are_twitchs() {
        // V102-11 They run through the mod tools, so plugins can't take them over.
        for name in ["ban", "timeout", "unban", "untimeout", "warn"] {
            assert!(is_mod_command(name) && reserved(name), "{name}");
        }
        assert!(reserved("user"));
    }

    #[test]
    fn completion_offers_what_the_chat_can_use() {
        // V1041-01 Every built-in is offered somewhere: mod commands have a need.
        for name in OWN.iter().chain(MOD_COMMANDS) {
            assert!(!is_mod_command(name) || need(name).is_some(), "{name}");
        }
        let has = |list: &[&str], names: &[&str]| names.iter().all(|n| list.contains(n));
        let none = |list: &[&str], names: &[&str]| names.iter().all(|n| !list.contains(n));
        // Anonymous: nothing that sends.
        let anon = usable(None, false);
        assert!(has(&anon, &["user", "usercard", "logs", "search", "popout", "help", "echo"]));
        assert!(none(&anon, &["me", "w", "r", "tl", "color", "cosmetics", "block", "vote", "ban", "nuke"]));
        let viewer = usable(None, true);
        assert!(has(&viewer, &["me", "w", "whisper", "tl", "color", "cosmetics", "user"]));
        assert!(none(&viewer, &["ban", "timeout", "unban", "warn", "nuke", "slow"]));
        // V108-C27 Anyone may list a channel's roles.
        assert!(has(&anon, &["mods", "vips", "roles"]) && !writes("mods"));
        let m = usable(Some(ModRole::Moderator), true);
        assert!(has(&m, &["ban", "timeout", "unban", "untimeout", "warn", "nuke", "so", "pin", "r9kbeta"]));
        assert!(none(&m, &["mod", "unmod", "vip", "unvip", "raid", "commercial"]));
        let lead = usable(Some(ModRole::LeadModerator), true);
        assert!(has(&lead, &["mod", "unvip"]) && none(&lead, &["raid", "marker"]));
        // V112-21 Everything a mod gets, too.
        assert!(m.iter().all(|c| lead.contains(c)), "a lead mod misses a mod command");
        let owner = usable(Some(ModRole::Broadcaster), true);
        assert!(has(&owner, &["raid", "unraid", "mods", "vips", "commercial", "marker", "ban"]));
        // V1051-04 The 7TV commands are offered signed in, never anonymous.
        assert!(has(&viewer, &["combo", "paint", "badge"]) && none(&anon, &["combo", "paint", "badge"]));
        assert!(super::super::cosmetics::NAMES.iter().all(|n| OWN.contains(n)));
        // I106-3 Same for the 7TV emote commands.
        assert!(has(&viewer, &["add", "remove", "rename"]) && none(&anon, &["add", "remove", "rename"]));
        assert!(super::super::seventv_edit::NAMES.iter().all(|n| OWN.contains(n)));
        assert!(super::super::cyextv_edit::NAMES.iter().all(|n| OWN.contains(n)));
        assert!(super::super::emote_route::VERBS.iter().all(|n| OWN.contains(n)));
        // V111-03 /steal writes as you; /whoadded only reads, so anyone may.
        assert!(has(&viewer, &["steal", "yoink"]) && none(&anon, &["steal", "yoink"]));
        assert!(has(&anon, &["whoadded"]) && !writes("whoadded") && writes("steal"));
        // Sorted, once each.
        assert!(owner.windows(2).all(|w| w[0] < w[1]));
    }

    /// V112-24 One set of emote commands for both services: the 7 ones (never shipped) are gone.
    #[test]
    fn emote_commands_are_one_set() {
        for verb in super::super::emote_route::VERBS {
            let seven = format!("7{verb}");
            assert!(OWN.contains(&verb) && !OWN.contains(&seven.as_str()), "{verb}");
            assert!(!SIGNED_IN.contains(&seven.as_str()) && !LOCAL.contains(&seven.as_str()), "{seven}");
        }
    }
}
