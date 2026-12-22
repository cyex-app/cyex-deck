import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

import type { Avatar } from './bindings/Avatar';
import type { BotCommand } from './bindings/BotCommand';
import type { EditDone } from './bindings/EditDone';
import type { EditOp } from './bindings/EditOp';
import type { EditOptions } from './bindings/EditOptions';
import type { EmoteCard } from './bindings/EmoteCard';
import type { EmoteMenu } from './bindings/EmoteMenu';
import type { Looks } from './bindings/Looks';
import type { NameCheck } from './bindings/NameCheck';
import type { Provider } from './bindings/Provider';
import type { Reachability } from './bindings/Reachability';
import type { RoomBadges } from './bindings/RoomBadges';

export const emotesIpc = {
  /** JilTV badges by login in this channel; null when off or not reachable. */
  jiltv: (channel: string, users: string[]) =>
    invoke<Record<string, [string, string]> | null>('emotes_jiltv_badges', { channel, users }),
  /** Who wears what among these users (1.37-1.39). */
  looks: (users: string[]) => invoke<Looks>('emotes_looks', { users }),
  /** V109-F78 Read this user's 7TV paint and badge when a card opens; the answer arrives as a looks push. */
  cardLook: (twitchId: string) => invoke<void>('emotes_card_look', { twitchId }),
  /** Looks that changed, a quarter second after. */
  onLooks: (cb: (looks: Looks) => void) => listen<Looks>('emotes:looks', (e) => cb(e.payload)),
  /** V108-N06 An artwork comparison changed cross-provider deduplication. */
  onBadgeSets: (cb: () => void) => listen<null>('emotes:badge-sets', () => cb()),
  /** V108-C35 An account's Twitch emotes changed (a hype train, a points unlock): menus read again. */
  onMineChanged: (cb: (account: string) => void) =>
    listen<{ account: string }>('emotes:mine-changed', (e) => cb(e.payload.account)),
  /** V113-33 A channel's emotes changed live (empty: personal sets or globals, every chat). */
  onChanged: (cb: (login: string) => void) => listen<string>('emotes:changed', (e) => cb(e.payload)),
  /** A channel's emotes finished loading. */
  onLoaded: (cb: (login: string) => void) => listen<string>('emotes:loaded', (e) => cb(e.payload)),
  /** 1.40 */
  menu: (login: string, account: string | null) => invoke<EmoteMenu>('emotes_menu', { login, account }),
  /** 1.41 */
  card: (login: string, provider: Provider, id: string, name: string, sender: string | null = null) =>
    invoke<EmoteCard>('emotes_card', { login, provider, id, name, sender }),
  /** 1.39 FFZ's mod and VIP pictures. */
  roomBadges: (login: string) => invoke<RoomBadges>('emotes_room_badges', { login }),
  /** C13 */
  botCommands: (login: string) => invoke<BotCommand[]>('emotes_bot_commands', { login }),
  /** C23 */
  /** V108-C16 Their 7TV user id, or null without a 7TV account. */
  seventvUser: (twitchId: string) => invoke<string | null>('emotes_seventv_user', { twitchId }),
  /** V116-16 Test builds: the local stand-in for the 7TV picture mirror, else null. */
  cdnMock: () => invoke<string | null>('emotes_cdn_mock'),
  avatar: (login: string) => invoke<Avatar | null>('emotes_avatar', { login }),
  /** V113-21 cyex.tv's picture by Twitch user id. */
  cyextvAvatar: (userId: string) => invoke<Avatar | null>('emotes_cyextv_avatar', { userId }),
  /** V106-31/32 Reads what the account can edit on 7TV. */
  editWarm: (account: string, fresh = false) => invoke<Reachability>('emotes_edit_warm', { account, fresh }),
  /** V106-31/32 What to offer for one emote. No network. */
  editOptions: (account: string, login: string, emoteId: string, name: string) =>
    invoke<EditOptions>('emotes_edit_options', { account, login, emoteId, name }),
  /** V106-31/32 Whether a name is free in a set. */
  editName: (account: string, setId: string, alias: string, renameFrom: string | null = null) =>
    invoke<NameCheck>('emotes_edit_name', { account, setId, alias, renameFrom }),
  /** V106-31/32 Rejects with an EditFail. */
  edit: (account: string, op: EditOp) => invoke<EditDone>('emotes_edit', { account, op }),
};
