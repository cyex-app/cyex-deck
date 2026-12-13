// V115-ST1..ST16 Watch stats: everything stays on this PC. These wrappers are the only way the
// Stats code reaches Rust; nothing here talks to the network.

import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

import type { WatchCategoryPage } from './bindings/WatchCategoryPage';
import type { WatchCategoryRow } from './bindings/WatchCategoryRow';
import type { WatchChannelPage } from './bindings/WatchChannelPage';
import type { WatchChannelRow } from './bindings/WatchChannelRow';
import type { WatchChat } from './bindings/WatchChat';
import type { WatchClipRow } from './bindings/WatchClipRow';
import type { WatchDay } from './bindings/WatchDay';
import type { WatchDayRow } from './bindings/WatchDayRow';
import type { WatchDelete } from './bindings/WatchDelete';
import type { WatchMilestones } from './bindings/WatchMilestones';
import type { WatchOverview } from './bindings/WatchOverview';
import type { WatchRange } from './bindings/WatchRange';
import type { WatchReport } from './bindings/WatchReport';
import type { WatchStatus } from './bindings/WatchStatus';
import type { WatchStreamList } from './bindings/WatchStreamList';
import type { WatchStreamSort } from './bindings/WatchStreamSort';

// The `stats` settings partition (V115-ST4) and the commands' types, generated (ts-rs).
export type { StatsKeep } from './bindings/StatsKeep';
export type { StatsMilestones } from './bindings/StatsMilestones';
export type { StatsSettings } from './bindings/StatsSettings';
export type { WatchAbout } from './bindings/WatchAbout';
export type { WatchAccountCount } from './bindings/WatchAccountCount';
export type { WatchAccountRef } from './bindings/WatchAccountRef';
export type { WatchCategoryPage } from './bindings/WatchCategoryPage';
export type { WatchCategoryRow } from './bindings/WatchCategoryRow';
export type { WatchChannel } from './bindings/WatchChannel';
export type { WatchChannelPage } from './bindings/WatchChannelPage';
export type { WatchChannelRow } from './bindings/WatchChannelRow';
export type { WatchChat } from './bindings/WatchChat';
export type { WatchChatChannel } from './bindings/WatchChatChannel';
export type { WatchChip } from './bindings/WatchChip';
export type { WatchClip } from './bindings/WatchClip';
export type { WatchClipRow } from './bindings/WatchClipRow';
export type { WatchDay } from './bindings/WatchDay';
export type { WatchDayCount } from './bindings/WatchDayCount';
export type { WatchDayRow } from './bindings/WatchDayRow';
export type { WatchDelete } from './bindings/WatchDelete';
export type { WatchEmote } from './bindings/WatchEmote';
export type { WatchGroup } from './bindings/WatchGroup';
export type { WatchKind } from './bindings/WatchKind';
export type { WatchMilestone } from './bindings/WatchMilestone';
export type { WatchMilestones } from './bindings/WatchMilestones';
export type { WatchMonthBar } from './bindings/WatchMonthBar';
export type { WatchNext } from './bindings/WatchNext';
export type { WatchOverview } from './bindings/WatchOverview';
export type { WatchPart } from './bindings/WatchPart';
export type { WatchPiece } from './bindings/WatchPiece';
export type { WatchRange } from './bindings/WatchRange';
export type { WatchReport } from './bindings/WatchReport';
export type { WatchResume } from './bindings/WatchResume';
export type { WatchStatus } from './bindings/WatchStatus';
export type { WatchStreamList } from './bindings/WatchStreamList';
export type { WatchStreamRow } from './bindings/WatchStreamRow';
export type { WatchStreamSort } from './bindings/WatchStreamSort';
export type { WatchStretch } from './bindings/WatchStretch';
export type { WatchTotals } from './bindings/WatchTotals';
export type { WatchVod } from './bindings/WatchVod';

export const statsIpc = {
  /** V115-ST2 Pieces this window measured; Rust drops what the rules say. Rejects when they
   *  weren't saved (the page keeps them for its next send). `open`: this window counts or holds
   *  pieces (true), or this is its last send (false), so a close waits for it; null: as it was. */
  watch: (reports: WatchReport[], open: boolean | null = null) => invoke<void>('stats_watch', { reports, open }),
  status: () => invoke<WatchStatus>('stats_status'),
  overview: (range: WatchRange) => invoke<WatchOverview>('stats_overview', { range }),
  history: (month: string) => invoke<WatchDayRow[]>('stats_history', { month }),
  day: (day: string) => invoke<WatchDay | null>('stats_day', { day }),
  channels: (range: WatchRange) => invoke<WatchChannelRow[]>('stats_channels', { range }),
  channel: (key: string, range: WatchRange) => invoke<WatchChannelPage | null>('stats_channel', { key, range }),
  categories: (range: WatchRange) => invoke<WatchCategoryRow[]>('stats_categories', { range }),
  category: (name: string | null, range: WatchRange) => invoke<WatchCategoryPage | null>('stats_category', { name, range }),
  streams: (channel: string | null, sort: WatchStreamSort, offset: number, limit: number) =>
    invoke<WatchStreamList>('stats_streams', { channel, sort, offset, limit }),
  clips: (range: WatchRange) => invoke<WatchClipRow[]>('stats_clips', { range }),
  chat: (account: string | null, range: WatchRange) => invoke<WatchChat>('stats_chat', { account, range }),
  milestones: () => invoke<WatchMilestones>('stats_milestones'),
  /** V115-ST13 Rust's save dialog; false when cancelled. */
  export: () => invoke<boolean>('stats_export'),
  /** V115-ST14 */
  remove: (scope: WatchDelete) => invoke<void>('stats_delete', { scope }),
  /** After a write, main window only, at most once a minute. */
  onChanged: (handler: () => void) => listen('stats:changed', () => handler()),
  /** This window closes or the app quits: Rust waits briefly for the last send. */
  onFlush: (handler: () => void) => listen('stats:flush', () => handler()),
};
