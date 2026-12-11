// Moderation (09): the role gate (1.57), running a mod command, the mod view's board
// (1.48) and its queue actions (1.56, M2, M3), mass actions (1.55) and /nuke (M1).

import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

import type { BannedPage } from './bindings/BannedPage';
import type { BannedUser } from './bindings/BannedUser';
import type { BlockedTerm } from './bindings/BlockedTerm';
import type { Board0 } from './bindings/Board0';
import type { ModRole } from './bindings/ModRole';
import type { RoleChange } from './bindings/RoleChange';
import type { RoleEntry } from './bindings/RoleEntry';
import type { MassbanProgress } from './bindings/MassbanProgress';
import type { ModHistory } from './bindings/ModHistory';
import type { NukePreview } from './bindings/NukePreview';
import type { PastUnban } from './bindings/PastUnban';
import type { Shield } from './bindings/Shield';
import type { UnbanRequest } from './bindings/UnbanRequest';

export type { ModRole };

export const modIpc = {
  /** 1.57, V102-21 Every open account's role per channel; `onRoles` brings changes. */
  roles: () => invoke<RoleEntry[]>('mod_roles'),
  onRoles: (handler: (list: RoleEntry[]) => void) => listen<RoleEntry[]>('mod:roles', (e) => handler(e.payload)),
  /** V107-M8 Someone was modded, unmodded, made a VIP or not, by us or another mod. */
  onStanding: (handler: (c: RoleChange) => void) => listen<RoleChange>('mod:standing', (e) => handler(e.payload)),
  /** Runs a mod command, e.g. name "ban", args "spammer bots". Returns a line to show. */
  run: (account: string, channel: string, name: string, args: string) =>
    invoke<string | null>('mod_run', { account, channel, name, args }),
  /** M11 Sends a message and pins it for `secs`. */
  pinSend: (account: string, channel: string, text: string, secs: number) =>
    invoke<void>('mod_pin_send', { account, channel, text, secs }),
  channelId: (channel: string) => invoke<string | null>('mod_channel_id', { channel }),
  view: (channelId: string) => invoke<Board0>('mod_view', { channelId }),
  /** V103-15 Twitch's history of the channel's mod actions into its board: the first page
   * once, or with `older` the next one. GQL sign-in only. */
  actionsHistory: (account: string, channel: string, older: boolean) =>
    invoke<void>('mod_actions_history', { account, channel, older }),
  automod: (account: string, channel: string, msgId: string, allow: boolean) =>
    invoke<void>('mod_automod', { account, channel, msgId, allow }),
  /** V107-R31 The channel's blocked terms (Helix), every page. */
  blockedTerms: (account: string, channel: string) => invoke<BlockedTerm[]>('mod_blocked_terms', { account, channel }),
  addBlockedTerm: (account: string, channel: string, text: string) =>
    invoke<BlockedTerm>('mod_add_blocked_term', { account, channel, text }),
  removeBlockedTerm: (account: string, channel: string, id: string) =>
    invoke<void>('mod_remove_blocked_term', { account, channel, id }),
  unbanRequests: (account: string, channel: string) =>
    invoke<UnbanRequest[]>('mod_unban_requests', { account, channel }),
  /** V108-C36 Every unban request the user made in the channel, newest first (GQL only). */
  unbanPast: (account: string, channel: string, userId: string) =>
    invoke<PastUnban[]>('mod_unban_past', { account, channel, userId }),
  resolveUnban: (account: string, channel: string, id: string, approve: boolean, note: string) =>
    invoke<void>('mod_resolve_unban', { account, channel, id, approve, note }),
  history: (account: string, channel: string, targetId: string) =>
    invoke<ModHistory>('mod_history', { account, channel, targetId }),
  addComment: (account: string, channel: string, targetId: string, text: string, shareable: boolean) =>
    invoke<void>('mod_comment_add', { account, channel, targetId, text, shareable }),
  deleteComment: (account: string, channel: string, id: string) =>
    invoke<void>('mod_comment_delete', { account, channel, id }),
  nukePreview: (account: string, channel: string, args: string) =>
    invoke<NukePreview>('mod_nuke_preview', { account, channel, args }),
  massban: (account: string, channel: string, logins: string[], secs: number | null, reason: string, unban = false) =>
    invoke<number>('mod_massban', { account, channel, logins, secs, reason, unban }),
  stopMassban: (channelId: string, account: string) => invoke<void>('mod_massban_stop', { channelId, account }),
  onBoard: (channelId: string, handler: (b: Board0) => void) =>
    listen<Board0>(`mod:view:${channelId}`, (e) => handler(e.payload)),
  onMassban: (handler: (p: MassbanProgress) => void) =>
    listen<MassbanProgress>('mod:massban', (e) => handler(e.payload)),
  /** V114-07 The channel's Shield Mode (`null` while unknown); changes come on `onShield`. */
  shield: (account: string, channel: string) => invoke<Shield | null>('mod_shield', { account, channel }),
  /** V114-07 Ask first before turning it on (`ShieldConfirm`); off needs no confirm. */
  setShield: (account: string, channel: string, on: boolean) => invoke<void>('mod_set_shield', { account, channel, on }),
  onShield: (handler: (s: Shield) => void) => listen<Shield>('mod:shield', (e) => handler(e.payload)),
  /** V114-11 A page of the channel's bans and timeouts (Helix), newest first. */
  banned: (account: string, channel: string, after: string | null = null) =>
    invoke<BannedPage>('mod_banned', { account, channel, after }),
  bannedFind: (account: string, channel: string, who: string) =>
    invoke<BannedUser | null>('mod_banned_find', { account, channel, who }),
  /** V114-12 The mods in chat now, A-Z. */
  activeMods: (channel: string) => invoke<string[]>('mod_active_mods', { channel }),
};
