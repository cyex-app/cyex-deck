// Stream manager (10, 1.35, X4): the broadcaster's own channel. Every action runs GQL
// first, Helix otherwise (D30), on the manager account's channel.

import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

import type { AdSchedule } from './bindings/AdSchedule';
import type { BroadcastExtras } from './bindings/BroadcastExtras';
import type { BroadcastInfo } from './bindings/BroadcastInfo';
import type { CategoryHit } from './bindings/CategoryHit';
import type { ChannelEdit } from './bindings/ChannelEdit';
import type { ChatModes } from './bindings/ChatModes';
import type { DashboardLimits } from './bindings/DashboardLimits';
import type { ObsFile } from './bindings/ObsFile';
import type { SmActivity } from './bindings/SmActivity';
import type { SmAdEdit } from './bindings/SmAdEdit';
import type { SmAdSettings } from './bindings/SmAdSettings';
import type { SmBroadcaster } from './bindings/SmBroadcaster';
import type { SmGoals } from './bindings/SmGoals';
import type { SmMode } from './bindings/SmMode';
import type { SmOpen } from './bindings/SmOpen';
import type { SmPoll } from './bindings/SmPoll';
import type { SmPrediction } from './bindings/SmPrediction';
import type { SmPredictionEnd } from './bindings/SmPredictionEnd';
import type { SmRaid } from './bindings/SmRaid';
import type { SmRaidPick } from './bindings/SmRaidPick';
import type { SmStats } from './bindings/SmStats';
import type { SmTogether } from './bindings/SmTogether';
import type { Snoozed } from './bindings/Snoozed';
import type { VotesUpdate } from './bindings/VotesUpdate';

export const smIpc = {
  /** The account that runs the manager, or null when none can. */
  manager: () => invoke<SmBroadcaster | null>('sm_manager'),
  /** Ref-counted: starts the feed and stats on the first open. */
  open: () => invoke<SmOpen>('sm_open'),
  close: () => invoke<void>('sm_close'),
  info: () => invoke<BroadcastInfo>('sm_info'),
  setInfo: (edit: ChannelEdit) => invoke<void>('sm_set_info', { edit }),
  /** V114-16 Content labels and branded content; null when the sign-in lacks the scope. */
  infoExtras: () => invoke<BroadcastExtras | null>('sm_info_extras'),
  /** V114-18 Creator goals, hype train and charity progress. */
  goals: () => invoke<SmGoals>('sm_goals'),
  /** V114-19 An announcement (`primary`, `blue`, `green`, `orange`, `purple`) and a shoutout. */
  announce: (color: string, text: string) => invoke<void>('sm_announce', { color, text }),
  shoutout: (login: string) => invoke<void>('sm_shoutout', { login }),
  categories: (query: string) => invoke<CategoryHit[]>('sm_categories', { query }),
  marker: (description: string) => invoke<void>('sm_marker', { description }),
  markers: () => invoke<string[]>('sm_markers'),
  modes: () => invoke<ChatModes>('sm_modes'),
  setMode: (mode: SmMode) => invoke<ChatModes>('sm_set_mode', { mode }),
  commercial: (secs: number) => invoke<number>('sm_commercial', { secs }),
  adSchedule: () => invoke<AdSchedule>('sm_ad_schedule'),
  snooze: () => invoke<Snoozed>('sm_snooze'),
  raid: (login: string) => invoke<void>('sm_raid', { login }),
  unraid: () => invoke<void>('sm_unraid'),
  /** D2 Sends the raid without waiting out the countdown. */
  raidNow: () => invoke<void>('sm_raid_now'),
  raidPicks: () => invoke<SmRaidPick[]>('sm_raid_picks'),
  /** D4 Plays an alert again (`replay`) or skips it, in Twitch's alert box. */
  alert: (id: string, replay: boolean) => invoke<void>('sm_alert', { id, replay }),
  /** D5 Null without the sign-in with a code. */
  adSettings: () => invoke<SmAdSettings | null>('sm_ad_settings'),
  setAdSettings: (edit: SmAdEdit) => invoke<void>('sm_set_ad_settings', { edit }),
  /** D6 */
  joinAnswer: (userId: string, approve: boolean) => invoke<void>('sm_join_answer', { userId, approve }),
  autoAdd: (session: string | null, on: boolean) => invoke<void>('sm_auto_add', { session, on }),
  votes: () => invoke<VotesUpdate | null>('sm_votes'),
  createPoll: (poll: SmPoll) => invoke<void>('sm_create_poll', { poll }),
  endPoll: (id: string, archive: boolean) => invoke<void>('sm_end_poll', { id, archive }),
  createPrediction: (prediction: SmPrediction) => invoke<void>('sm_create_prediction', { prediction }),
  endPrediction: (id: string, end: SmPredictionEnd) => invoke<void>('sm_end_prediction', { id, end }),
  together: () => invoke<SmTogether>('sm_together'),
  togetherStart: () => invoke<void>('sm_together_start'),
  togetherEnd: (session: string) => invoke<void>('sm_together_end', { session }),
  togetherInvite: (session: string, login: string) => invoke<void>('sm_together_invite', { session, login }),
  togetherUninvite: (session: string, guest: string) => invoke<void>('sm_together_uninvite', { session, guest }),
  togetherSlot: (session: string, guest: string, slot: string, clear: boolean) =>
    invoke<void>('sm_together_slot', { session, guest, slot, clear }),
  obsFolder: () => invoke<string | null>('sm_obs_folder'),
  obsOpen: () => invoke<void>('sm_obs_open'),
  /** V106-15 The picked folder, or null when cancelled. */
  obsPickFolder: () => invoke<string | null>('sm_obs_pick_folder'),
  /** V106-16 The status files table. */
  obsFiles: () => invoke<ObsFile[]>('sm_obs_files'),
  obsOpenFile: (name: string) => invoke<void>('sm_obs_open_file', { name }),
  /** V107-R41 Stops the running bulk change after its current request. */
  bulkStop: () => invoke<void>('sm_bulk_stop'),
  /** V107-R41 The limits Rust checks; the panels show these. */
  limits: () => invoke<DashboardLimits>('sm_limits'),
  onStats: (f: (s: SmStats) => void): Promise<UnlistenFn> => listen<SmStats>('stream:stats', (e) => f(e.payload)),
  onActivity: (f: (a: SmActivity) => void): Promise<UnlistenFn> =>
    listen<SmActivity>('stream:activity', (e) => f(e.payload)),
  /** D1 The whole feed, once its history came in. */
  onActivityAll: (f: (a: SmActivity[]) => void): Promise<UnlistenFn> =>
    listen<SmActivity[]>('stream:activity-all', (e) => f(e.payload)),
  /** D4 An alert moved in Twitch's alert box: [alert id, status]. */
  onAlert: (f: (id: string, status: string) => void): Promise<UnlistenFn> =>
    listen<[string, string]>('stream:alert', (e) => f(e.payload[0], e.payload[1])),
  /** D2 The raid counting down, or null once it went or was called off. */
  onRaid: (f: (r: SmRaid | null) => void): Promise<UnlistenFn> => listen<SmRaid | null>('stream:raid', (e) => f(e.payload)),
  /** D5, D7 The ad schedule changed on Twitch's side. */
  onAds: (f: () => void): Promise<UnlistenFn> => listen('stream:ads', () => f()),
  /** D6 Join requests changed. */
  onTogether: (f: () => void): Promise<UnlistenFn> => listen('stream:together', () => f()),
};

/** V110-N13 Polls and predictions on a channel `account` moderates (or its own): GQL only
 *  off the own channel. `watch` keeps the chat's vote watcher on while a card shows. */
export const modVotesIpc = {
  watch: (account: string, channel: string) => invoke<void>('mod_votes_watch', { account, channel }),
  unwatch: (channel: string) => invoke<void>('mod_votes_unwatch', { channel }),
  createPoll: (account: string, channel: string, poll: SmPoll) => invoke<void>('mod_create_poll', { account, channel, poll }),
  endPoll: (account: string, channel: string, id: string, archive: boolean) =>
    invoke<void>('mod_end_poll', { account, channel, id, archive }),
  createPrediction: (account: string, channel: string, prediction: SmPrediction) =>
    invoke<void>('mod_create_prediction', { account, channel, prediction }),
  endPrediction: (account: string, channel: string, id: string, end: SmPredictionEnd) =>
    invoke<void>('mod_end_prediction', { account, channel, id, end }),
};
