//! Miner commands (08): status, log (W4), stats (1.32), adding a channel (1.34), stars
//! (V114-47), per-channel switches (V114-53), "Add channels" for a badge (V114-49) and recent
//! bets (V114-52). The list itself is edited as settings.

use cyex_miner::recent::Bet as RecentBet;
use cyex_miner::stats::Stats;
use cyex_settings::Partition;
use cyex_settings::schema::{ChannelSwitches, MAX_MINER_CHANNELS, MAX_MINER_SKIP, MAX_PICKED, Miner, TabChannel};
use tauri::{AppHandle, Manager};

use crate::miner::log::LogLine;
use crate::miner::stats::{self, StatsChannel};
use crate::miner::{self as m, MinerStatus};
use crate::settings::Settings;

use super::CmdResult;

#[tauri::command]
pub fn miner_status(app: AppHandle) -> MinerStatus {
    m::status(&app)
}

/// V115-P2 The Miner page opened or closed: `miner:status` carries the channel rows only while
/// it is open. The status now, with the rows when `on`.
#[tauri::command]
pub fn miner_rows(app: AppHandle, window: tauri::Window, on: bool) -> MinerStatus {
    m::watch_rows(&app, window.label(), on)
}

#[tauri::command]
pub fn miner_log(app: AppHandle) -> Vec<LogLine> {
    m::log::lines(&app)
}

/// V106-27 Empties the log in every window.
#[tauri::command]
pub fn miner_log_clear(app: AppHandle) {
    m::log::clear(&app);
}

/// V107-R8 Avatars and who's live while the miner is off, once per view open.
#[tauri::command]
pub async fn miner_peek(app: AppHandle) -> Vec<m::MinedChannel> {
    m::peek::peek(&app).await
}

/// Whose stats show: the mining account, else the one picked, else the default.
fn stats_account(app: &AppHandle) -> Option<String> {
    m::account(app)
        .or_else(|| app.state::<Settings>().read::<Miner>(Partition::Miner).account)
        .or_else(|| crate::auth::accounts(app).default_id)
}

// Off the UI thread, like `miner_stats`: it reads the stats folder.
#[tauri::command(async)]
pub fn miner_stats_channels(app: AppHandle) -> Vec<StatsChannel> {
    stats_account(&app).map_or_else(Vec::new, |a| stats::channels(&app, &a))
}

/// One channel's stats, or all channels' with `channel` unset.
#[tauri::command]
pub async fn miner_stats(app: AppHandle, channel: Option<String>) -> Stats {
    let Some(account) = stats_account(&app) else {
        return Stats::default();
    };
    tauri::async_runtime::spawn_blocking(move || stats::summary(&app, &account, channel.as_deref()))
        .await
        .unwrap_or_default()
}

#[tauri::command]
pub fn miner_stats_clear(app: AppHandle, channel: Option<String>) -> CmdResult<()> {
    let account = stats_account(&app).ok_or("No account.")?;
    stats::clear(&app, &account, channel.as_deref())
}

/// 1.34 Adds a channel at the bottom of the list. False if it was there already.
#[tauri::command]
pub fn miner_add(app: AppHandle, channel: TabChannel) -> CmdResult<bool> {
    let mut added = false;
    app.state::<Settings>()
        .update::<Miner>(&app, Partition::Miner, |s| {
            added = s.add(channel);
            added
        })?;
    Ok(added)
}

/// V116-06 Skips a follow or takes it back, on the file as it is now (two quick clicks can't
/// overwrite each other). A full skip list says so; nothing is cut off.
#[tauri::command]
pub fn miner_skip(app: AppHandle, channel: TabChannel, on: bool) -> CmdResult<()> {
    let mut full = false;
    app.state::<Settings>()
        .update::<Miner>(&app, Partition::Miner, |s| {
            let before = s.skip.len();
            full = !s.skip_follow(channel, on);
            s.skip.len() != before
        })?;
    if full {
        return Err(format!(
            "You can skip up to {} follows. Turn off Use my follows and add the channels you want to your list instead.",
            cyex_core::number::grouped(MAX_MINER_SKIP as u64)
        ));
    }
    Ok(())
}

/// V110-U68 Picks or unpicks one badge campaign to earn.
#[tauri::command]
pub fn miner_badge_pick(app: AppHandle, campaign: String, on: bool) -> CmdResult<()> {
    let mut full = false;
    app.state::<Settings>()
        .update::<Miner>(&app, Partition::Miner, |s| {
            let before = s.badges.picked.clone();
            full = !s.badges.pick(&campaign, on);
            s.badges.picked != before
        })?;
    if full {
        return Err(format!("You can pick up to {MAX_PICKED} badges."));
    }
    Ok(())
}

/// V110-U68 "All": earn every badge that can be earned by watching.
#[tauri::command]
pub fn miner_badges_auto(app: AppHandle, on: bool) -> CmdResult<()> {
    app.state::<Settings>()
        .update::<Miner>(&app, Partition::Miner, |s| {
            let changed = s.badges.auto != on;
            s.badges.auto = on;
            changed
        })?;
    Ok(())
}

/// V114-23 The Drops view: campaigns, the inventory and what was earned. Read again
/// when a minute has passed or `force` is set; never starts the miner.
#[tauri::command]
pub async fn miner_drops(app: AppHandle, force: bool) -> CmdResult<m::view::DropsView> {
    m::view::read(&app, force).await
}

/// V114-23 Claims one earned drop from the Drops view. False when Twitch said no.
#[tauri::command]
pub async fn miner_drop_claim(app: AppHandle, instance: String) -> CmdResult<bool> {
    m::view::claim(&app, &instance).await
}

/// V114-47 Stars or unstars a channel (no limit of 2 since; capped like the list).
#[tauri::command]
pub fn miner_star(app: AppHandle, channel: TabChannel, on: bool) -> CmdResult<()> {
    star(&app, channel, on)
}

fn star(app: &AppHandle, channel: TabChannel, on: bool) -> CmdResult<()> {
    let mut full = false;
    app.state::<Settings>()
        .update::<Miner>(app, Partition::Miner, |s| {
            let before = s.starred.len();
            full = !s.star(channel, on);
            s.starred.len() != before
        })?;
    if full {
        return Err(format!("You can star up to {} channels.", cyex_core::number::grouped(MAX_MINER_CHANNELS as u64)));
    }
    Ok(())
}

/// 1.44 The old "Mine first": now a star (V114-47). Nothing makes room anymore, so it
/// always returns null. Kept until the UI calls `miner_star`.
#[tauri::command]
pub fn miner_first(app: AppHandle, channel: TabChannel, on: bool) -> CmdResult<Option<String>> {
    star(&app, channel, on).map(|()| None)
}

/// V114-53 Sets one channel's switches; values equal to the global settings aren't kept.
#[tauri::command]
pub fn miner_switches(app: AppHandle, channel: String, switches: ChannelSwitches) -> CmdResult<()> {
    let mut full = false;
    app.state::<Settings>()
        .update::<Miner>(&app, Partition::Miner, |s| {
            let before = s.overrides.clone();
            full = !s.set_switches(&channel, switches);
            s.overrides != before
        })?;
    if full {
        return Err("Too many channels have their own switches.".into());
    }
    Ok(())
}

/// V114-49 "Add channels": live channels that can earn this badge, found now. Their logins.
#[tauri::command]
pub async fn miner_badge_find(app: AppHandle, campaign: String) -> CmdResult<Vec<String>> {
    m::badges::find_now(&app, &campaign).await
}

/// V114-52 Bets placed this run, newest first (100 at most).
#[tauri::command]
pub fn miner_bets(app: AppHandle) -> Vec<RecentBet> {
    m::bets(&app)
}
