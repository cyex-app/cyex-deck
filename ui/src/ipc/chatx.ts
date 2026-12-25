// Phase 8 chat calls: search (F1, C29), feeds (F4), translation (C17), recordings (X6),
// polls and predictions (C4), power-ups (1.42), GIFs (1.43).

import { Channel, invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

import type { Celebration } from './bindings/Celebration';
import type { CheerInfo } from './bindings/CheerInfo';
import type { CheerSent } from './bindings/CheerSent';
import type { ChannelCatalog } from './bindings/ChannelCatalog';
import type { FeedEvent } from './bindings/FeedEvent';
import type { SharedChatUpdate } from './bindings/SharedChatUpdate';
import type { FeedLine } from './bindings/FeedLine';
import type { FeedOpened } from './bindings/FeedOpened';
import type { Gif } from './bindings/Gif';
import type { GifInfo } from './bindings/GifInfo';
import type { GifSent } from './bindings/GifSent';
import type { Moment } from './bindings/Moment';
import type { MomentsFound } from './bindings/MomentsFound';
import type { PowerUpBuy } from './bindings/PowerUpBuy';
import type { PowerUps } from './bindings/PowerUps';
import type { Rate } from './bindings/Rate';
import type { Recording } from './bindings/Recording';
import type { RecordingMeta } from './bindings/RecordingMeta';
import type { VotesUpdate } from './bindings/VotesUpdate';

export const chatxIpc = {
  /** `view` null searches every open chat. */
  search: (view: number | null, query: string) => invoke<FeedLine[]>('chat_search', { view, query }),
  feedOpen: (name: string, onEvents: (events: FeedEvent[]) => void) => {
    const channel = new Channel<FeedEvent[]>();
    channel.onmessage = onEvents;
    return invoke<FeedOpened>('feed_open', { name, onEvent: channel });
  },
  /** V118-93 Badge and cheer pictures of the channels a feed draws, as far as Rust has them. */
  feedCatalogs: (logins: string[]) => invoke<[string, ChannelCatalog][]>('feed_catalogs', { logins }),
  /** V107-MF Clear: only the lines the tab hid (`channel/id` keys). */
  feedClear: (name: string, keys: string[]) => invoke<void>('feed_clear', { name, keys }),
  feedClose: (view: number) => invoke<void>('feed_close', { view }),
  translate: (view: number, id: string) => invoke<void>('chat_translate', { view, id }),
  setLanguage: (lang: string) => invoke<void>('chat_set_language', { lang }),
  record: (view: number, on: boolean) => invoke<boolean>('chat_record', { view, on }),
  recording: (view: number) => invoke<boolean>('chat_recording_state', { view }),
  /** V108-N12 The channel's shared chat session now, everyone in it (itself included); no session and nobody when none is known. */
  sharedState: (channel: string) => invoke<SharedChatUpdate>('chat_shared_state', { channel }),
  /** V111-53 The line is still in a joined room of the channel. */
  hasLine: (channel: string, id: string) => invoke<boolean>('chat_has_line', { channel, id }),
  /** V114-30 The account (user id) a reply to this feed line goes out as; null when no signed-in chat has it. */
  replyAccount: (channel: string, id: string) => invoke<string | null>('chat_reply_account', { channel, id }),
  /** V114-30 Replies to a feed line in its own chat. */
  feedReply: (channel: string, id: string, account: string, text: string) => invoke<void>('chat_feed_reply', { channel, id, account, text }),
  onShared: (cb: (e: SharedChatUpdate) => void) => listen<SharedChatUpdate>('chat:shared', (e) => cb(e.payload)),
  recordings: () => invoke<RecordingMeta[]>('recordings_list'),
  /** X6 Meta and pictures; the events come over `onEvents` in parts, in order. */
  loadRecording: (id: string, onEvents: (part: [number, unknown][]) => void) => {
    const channel = new Channel<[number, unknown][]>();
    channel.onmessage = onEvents;
    return invoke<Recording>('recording_load', { id, onEvents: channel });
  },
  deleteRecording: (id: string) => invoke<void>('recording_delete', { id }),
  onRecording: (cb: (e: { channel: string; recording: boolean; reason?: string | null }) => void) =>
    listen<{ channel: string; recording: boolean; reason?: string | null }>('chat:recording', (e) => cb(e.payload)),
  votes: (login: string) => invoke<VotesUpdate | null>('chat_votes', { login }),
  onVotes: (cb: (v: VotesUpdate) => void) => listen<VotesUpdate>('chat:votes', (e) => cb(e.payload)),
  /** V108-N25 Moments found in a channel's chat so far, oldest first. */
  moments: (login: string) => invoke<Moment[]>('chat_moments', { login }),
  onMoments: (cb: (m: MomentsFound) => void) => listen<MomentsFound>('chat:moments', (e) => cb(e.payload)),
  /** V108-N10 Messages per second in a channel's chat. */
  rate: (login: string) => invoke<Rate>('chat_rate', { login }),
  vote: (view: number, choice: string, points?: number) => invoke<void>('chat_vote', { view, choice, points }),
  predict: (view: number, outcome: string, points: number) => invoke<void>('chat_predict', { view, outcome, points }),
  powerUps: (view: number) => invoke<PowerUps>('chat_power_ups', { view }),
  buyPowerUp: (view: number, what: PowerUpBuy, bits: number) => invoke<void>('chat_power_up', { view, what, bits }),
  // V107-Bn Cheering. `bits` is what the box showed; Rust checks it again and may ask first.
  cheerInfo: (view: number) => invoke<CheerInfo>('chat_cheer_info', { view }),
  // `careful`: ask even below the threshold (pasted or recalled).
  cheer: (view: number, text: string, bits: number, confirmed: boolean, careful: boolean) =>
    invoke<CheerSent>('chat_cheer', { view, text, bits, confirmed, careful }),
  onCelebration: (cb: (c: Celebration) => void) => listen<Celebration>('player:celebration', (e) => cb(e.payload)),
  gifInfo: (view: number) => invoke<GifInfo>('chat_gif_info', { view }),
  gifSearch: (view: number, query: string, offset: number) => invoke<Gif[]>('chat_gif_search', { view, query, offset }),
  gifSend: (view: number, gif: Gif, search: string) =>
    invoke<GifSent>('chat_gif_send', { view, id: gif.id, url: gif.url, search }),
};
