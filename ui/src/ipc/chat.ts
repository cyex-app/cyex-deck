import { Channel, invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

import type { SourceRoom } from './bindings/SourceRoom';
import type { CatalogUpdate } from './bindings/CatalogUpdate';
import type { ChannelCatalog } from './bindings/ChannelCatalog';
import type { Chatters } from './bindings/Chatters';
import type { ChatMessage } from './bindings/ChatMessage';
import type { ChatOpened } from './bindings/ChatOpened';
import type { ChatShown } from './bindings/ChatShown';
import type { GlobalCatalog } from './bindings/GlobalCatalog';
import type { ChatIdentity } from './bindings/ChatIdentity';
import type { Smilies } from './bindings/Smilies';
import type { EmoteRewardChoices } from './bindings/EmoteRewardChoices';
import type { Points } from './bindings/Points';
import type { Profile } from './bindings/Profile';
import type { RoomEvent } from './bindings/RoomEvent';
import type { LinkPreview } from './bindings/LinkPreview';
import type { MenuContext } from './bindings/MenuContext';
import type { UiAction } from './bindings/UiAction';

export const chatIpc = {
  /** Opens a view on a channel's chat. Events arrive in 50 ms batches until `close`. */
  /** `filters`: F3 filter ids the view shows messages through. `follows`: the mod view's
   * or the stream manager's own chat, not a regular one (V103-22). V118-52 `away`: the view starts
   * out of sight, so opening it shows nothing as far as the tab's count goes. */
  open: (
    login: string,
    account: string | null,
    filters: string[],
    onEvents: (events: RoomEvent[]) => void,
    follows = false,
    away = false,
  ) => {
    const channel = new Channel<RoomEvent[]>();
    channel.onmessage = onEvents;
    return invoke<ChatOpened>('chat_open', { login, account, filters, follows, away, onEvent: channel });
  },
  close: (view: number) => invoke<void>('chat_close', { view }),
  /** V116-01 The view's tab went out of sight (asleep, playing out of sight) or came back. */
  away: (view: number, away: boolean) => invoke<void>('chat_away', { view, away }),
  /** V109-F81 Sends the JOIN again for a chat that isn't in; true when it went out. */
  rejoin: (view: number) => invoke<boolean>('chat_rejoin', { view }),
  /** V111-08 F5: the room a view shows leaves and joins again; it says "Chat reloaded." once in. */
  reload: (view: number) => invoke<boolean>('chat_reload', { view }),
  /** V103-22 Where the regular chats show, by window, and which windows still load. */
  shown: () => invoke<ChatShown>('chat_shown'),
  onShown: (handler: (s: ChatShown) => void) => listen<ChatShown>('chat:shown', (e) => handler(e.payload)),
  /** Commands run in Rust (1.8); some ask the window to do something. */
  /** V116-14 `held`: a line of a held Ctrl+Enter (`first`: the keydown's own, never dropped). */
  send: (view: number, text: string, replyTo?: string, held?: { id: number; first: boolean }) =>
    invoke<UiAction | null>('chat_send', { view, text, replyTo, held }),
  /** V116-14 Enter came up on a held Ctrl+Enter: its repeat still waiting for its turn stays home. */
  holdEnd: (view: number, held: number) => invoke<void>('chat_hold_end', { view, held }),
  /** V111-30 Retry on a "Not sent" line (by its id): the same text once more, as plain chat. */
  retry: (view: number, lineId: string) => invoke<void>('chat_retry', { view, lineId }),
  /** S1 A menu entry or usercard button. */
  menu: (view: number, command: string, context: MenuContext) =>
    invoke<UiAction | null>('chat_menu', { view, command, context }),
  /** V1041-01 Command names (no `/`) this view can use, for Tab completion. */
  commands: (view: number) => invoke<string[]>('chat_commands', { view }),
  /** V1051-04 Tab's candidates for an argument of /combo, /paint and /badge. */
  commandArgs: (view: number, command: string, sub: string | null) =>
    invoke<string[]>('chat_command_args', { view, command, sub }),
  globalCatalog: () => invoke<GlobalCatalog>('chat_global_catalog'),
  channelCatalog: (login: string) => invoke<ChannelCatalog | null>('chat_channel_catalog', { login }),
  /** V108-C10 A Shared Chat source room's own badges, by room id. */
  /** V108-C10 V108-N12 A Shared Chat source channel: name, picture, its own badges. */
  sourceBadges: (roomId: string) => invoke<SourceRoom>('chat_source_badges', { roomId }),
  /** V108-BD A line's badge isn't in the channel's (or room's) catalog: Rust reads it again, throttled. */
  badgeMissing: (login: string | null, roomId: string | null) =>
    invoke<void>('chat_badge_missing', { login, roomId }),
  /** V108-BD A catalog read again with new badges, for every window. */
  onCatalog: (handler: (u: CatalogUpdate) => void) =>
    listen<CatalogUpdate>('chat:catalog', (e) => handler(e.payload)),
  points: (view: number, fresh = true) => invoke<Points | null>('chat_points', { view, fresh }),
  /** V114-35 Balance samples `[unix ms, balance]` of the channel, oldest first. */
  pointsHistory: (view: number) => invoke<[number, number][]>('chat_points_history', { view }),
  /** 1.48, V101-35 Everyone when `account` moderates there, else Twitch's sample. */
  viewers: (account: string | null, channel: string) => invoke<Chatters>('chat_viewers', { account, channel }),
  /** Resolves with a short line to show, e.g. "Redeemed." */
  /** `emote` is the pick for the two emote rewards. */
  redeem: (view: number, rewardId: string, text?: string, emote?: string) =>
    invoke<string>('chat_redeem', { view, rewardId, text, emote }),
  /** What the "choose an emote" rewards can still give. */
  emoteChoices: (view: number) => invoke<EmoteRewardChoices>('chat_emote_choices', { view }),
  /** 1.40 Badge picks and name color in a channel. */
  identity: (account: string, login: string) => invoke<ChatIdentity>('chat_identity', { account, login }),
  /** `channelId` `null` = everywhere; `set` `null` takes the badge off. */
  pickBadge: (account: string, channelId: string | null, set: string | null, version: string | null) =>
    invoke<void>('chat_pick_badge', { account, channelId, set, version }),
  setColor: (account: string, color: string) => invoke<void>('chat_set_color', { account, color }),
  /** V107-Mk Smiley style by Twitch's set name; answers with the read-back. */
  setSmilies: (account: string, name: string) => invoke<Smilies>('chat_set_smilies', { account, name }),
  userMessages: (channel: string, userId: string) =>
    invoke<ChatMessage[]>('chat_user_messages', { channel, userId }),
  /** V109-C01 Follow a reply thread (its first message's id): new lines in it ping like replies to you. */
  threadFollow: (channel: string, thread: string, on: boolean) => invoke<void>('chat_thread_follow', { channel, thread, on }),
  threadFollowed: (channel: string, thread: string) => invoke<boolean>('chat_thread_followed', { channel, thread }),
  /** X2 Where a link ends up after redirects, and 1.52 its card (V108-C25). Rust caches it. */
  resolveLink: (url: string) => invoke<LinkPreview | null>('chat_resolve_link', { url }),
  /** V110-C66 The same card for links on the trusted list only (Rust checks); `null` for any other. */
  embedLink: (url: string) => invoke<LinkPreview | null>('chat_embed_link', { url }),
  profile: (login?: string, id?: string) => invoke<Profile | null>('user_profile', { login, id }),
  openUsercard: (channel: string, login: string) => invoke<void>('window_open_usercard', { channel, login }),
};
