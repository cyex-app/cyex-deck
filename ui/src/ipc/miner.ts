// The points miner (08): status, log (W4), stats (1.32), adding a channel (1.34) and
// the two mined first (1.44). The list itself is edited as the `miner` settings.

import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

import type { BalanceUpdate } from './bindings/BalanceUpdate';
import type { DropsView } from './bindings/DropsView';
import type { LogLine } from './bindings/LogLine';
import type { MinedChannel } from './bindings/MinedChannel';
import type { MinerChannelSwitches } from './bindings/MinerChannelSwitches';
import type { MinerStatus } from './bindings/MinerStatus';
import type { RecentBet } from './bindings/RecentBet';
import type { Stats } from './bindings/Stats';
import type { StatsChannel } from './bindings/StatsChannel';
import type { TabChannel } from './bindings/TabChannel';

export const minerIpc = {
  status: () => invoke<MinerStatus>('miner_status'),
  /** V115-P2 The Miner page opened (`on`) or closed: `miner:status` carries the channel rows only while it is open. The status now. */
  rows: (on: boolean) => invoke<MinerStatus>('miner_rows', { on }),
  log: () => invoke<LogLine[]>('miner_log'),
  /** V107-R8 Avatars and who's live while the miner is off; Rust looks up at most once a minute. */
  peek: () => invoke<MinedChannel[]>('miner_peek'),
  /** V106-27 Empties the log in every window. */
  clearLog: () => invoke<void>('miner_log_clear'),
  statsChannels: () => invoke<StatsChannel[]>('miner_stats_channels'),
  /** One channel's stats, or every channel's with `channel` null. */
  stats: (channel: string | null) => invoke<Stats>('miner_stats', { channel }),
  clearStats: (channel: string | null) => invoke<void>('miner_stats_clear', { channel }),
  /** 1.34 False if it was in the list already. */
  add: (channel: TabChannel) => invoke<boolean>('miner_add', { channel }),
  /** V114-47 Stars or unstars a channel (the `starred` rule); rejects with a text when 500 are starred. */
  star: (channel: TabChannel, on: boolean) => invoke<void>('miner_star', { channel, on }),
  /** V116-06 Skips a follow or takes it back; rejects with a text when the skip list is full. */
  skip: (channel: TabChannel, on: boolean) => invoke<void>('miner_skip', { channel, on }),
  /** V114-53 One channel's own switches, by channel id; a value left out follows the global setting. */
  switches: (channel: string, switches: MinerChannelSwitches) => invoke<void>('miner_switches', { channel, switches }),
  /** V114-49 Looks for live channels that can earn one badge now; the logins added. Rejects with a text to show. */
  badgeFind: (campaign: string) => invoke<string[]>('miner_badge_find', { campaign }),
  /** V114-52 The bets of this session, newest first (100 at most). */
  bets: () => invoke<RecentBet[]>('miner_bets'),
  /** V110-U68 Picks or unpicks one badge campaign to earn. */
  badgePick: (campaign: string, on: boolean) => invoke<void>('miner_badge_pick', { campaign, on }),
  /** V110-U68 "All": earn every open badge on its own. */
  badgesAuto: (on: boolean) => invoke<void>('miner_badges_auto', { on }),
  /** V114-23 The Drops page: campaigns, inventory, history. Rust reads again after a minute, or at once with `force`. */
  drops: (force: boolean) => invoke<DropsView>('miner_drops', { force }),
  /** V114-23 Claims one earned drop; false when Twitch said no. */
  dropClaim: (instance: string) => invoke<boolean>('miner_drop_claim', { instance }),
  onStatus: (handler: (s: MinerStatus) => void) => listen<MinerStatus>('miner:status', (e) => handler(e.payload)),
  onLog: (handler: (l: LogLine) => void) => listen<LogLine>('miner:log', (e) => handler(e.payload)),
  /** V114-52 The whole list again whenever a bet is placed or settled. */
  onBets: (handler: (b: RecentBet[]) => void) => listen<RecentBet[]>('miner:bets', (e) => handler(e.payload)),
  onLogCleared: (handler: () => void) => listen('miner:log:cleared', () => handler()),
  /** A points balance changed, for the chat's points button. */
  onBalance: (handler: (b: BalanceUpdate) => void) =>
    listen<BalanceUpdate>('points:balance', (e) => handler(e.payload)),
};
