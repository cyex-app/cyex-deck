// V116-10 What plays, for Discord activity: picked here, gated in Rust (`app/src/discord_activity`).
//
// The tab on screen counts; when nothing plays there (or a page like Home is up), the tab kept
// playing out of sight (V102-15) does. A popped-out tab never counts. In a tab with several
// tiles the one with the sound counts; with one tile playing, that one; with several playing
// and none picked, nobody is named (Discord shows the generic line). Only a live stream is
// shared; a VOD, a rerun or a clip is sent as such and Rust shares nothing for it.

import type { OnAir } from '../../ipc/bindings/OnAir';
import type { OnAirKind } from '../../ipc/bindings/OnAirKind';

export interface TileAir {
  id: string;
  channel: { id: string; login: string; name: string };
  /** The channel's picture, if known. */
  picture: string | null;
  /** What plays in the tile, `null` for nothing (offline, chat only, a list page). */
  kind: OnAirKind | null;
}

/** What one tab plays: `heard` is the tile with the sound (null when every tile keeps its own). */
export function onAirOf(tiles: readonly TileAir[], heard: string | null): OnAir | null {
  const playing = tiles.filter((t) => t.kind !== null);
  if (!playing.length) return null;
  const one = playing.find((t) => t.id === heard) ?? (playing.length === 1 ? playing[0] : undefined);
  if (one) return { kind: one.kind as OnAirKind, channel: channelOf(one) };
  return { kind: playing.some((t) => t.kind === 'live') ? 'live' : (playing[0].kind as OnAirKind), channel: null };
}

/** The shown tab first, then the held one; `null` for either when there's none or it's popped out. */
export function pickOnAir(shown: OnAir | null, held: OnAir | null): OnAir | null {
  return shown ?? held;
}

function channelOf(t: TileAir): OnAir['channel'] {
  const name = t.channel.name.trim() || t.channel.login;
  const picture = t.picture?.startsWith('https://') ? t.picture : null;
  return { id: t.channel.id, login: t.channel.login.toLowerCase(), name, picture };
}

/** One tile's kind. `page` is the tile's player page, `overlay` a clip over the stream, `side`
 *  a clip or VOD beside a chat-only tile, `stream` the channel's stream if on air. */
export function tileKind(t: {
  feed: boolean;
  player: boolean;
  page: string;
  overlay: boolean;
  side: 'clip' | 'video' | null;
  stream: { rerun: boolean } | null;
}): OnAirKind | null {
  if (t.feed) return null;
  if (!t.player) return t.side === 'clip' ? 'clip' : t.side === 'video' ? 'vod' : null;
  if (t.overlay || t.page === 'clip') return 'clip';
  if (t.page === 'vod') return 'vod';
  if (t.page !== 'stream' || !t.stream) return null;
  return t.stream.rerun ? 'vod' : 'live';
}
