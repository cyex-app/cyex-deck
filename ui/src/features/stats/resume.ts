// V115-ST8/ST10 Opening what a stats row points at: the channel's tab, its VOD at a spot, its
// Videos page, a clip. Everything goes through the app's own tab code; nothing is fetched here.

import { type Channel, openChannel } from '../browse/open.svelte';
import type { Resolvers } from './lookup';
import { openTarget, tileState } from '../player/players.svelte';
import { tabs, tiles } from '../tabs/tabs.svelte';

export interface StatsNav {
  /** Shows a tab. */
  show: (tabId: string) => void;
  /** The account new tabs use. */
  account: () => string | null;
  /** A channel by login, for rows that only know the login (clips). */
  resolve: (login: string) => Promise<Channel | null>;
  /** V115-ST17/ST20 Display-only: names by id, box art by category name (the app's own lookups). */
  lookup: Resolvers;
}

/** A channel row's key is its id, or "@login" while the id isn't known. */
export async function channelOf(nav: StatsNav, c: { key: string; login: string; name: string }): Promise<Channel | null> {
  if (c.key && !c.key.startsWith('@')) return { id: c.key, login: c.login, name: c.name };
  return nav.resolve(c.login);
}

/** Opens (or shows) the channel's own tab and gives its tile. */
async function tileOf(nav: StatsNav, c: Channel) {
  await openChannel({ show: nav.show, account: nav.account }, c);
  const tab = tabs.list.find((t) => {
    const list = tiles(t);
    return list.length === 1 && list[0].channel.id === c.id;
  });
  return tab ? tiles(tab)[0] : null;
}

export async function openChannelTab(nav: StatsNav, c: { key: string; login: string; name: string }): Promise<void> {
  const ch = await channelOf(nav, c);
  if (ch) await tileOf(nav, ch);
}

/** "Continue in VOD" / "Watch again": the VOD in the channel's tab at `at` seconds. */
export async function openVodAt(nav: StatsNav, c: { key: string; login: string; name: string }, vodId: string, at: number): Promise<void> {
  const ch = await channelOf(nav, c);
  const tile = ch && (await tileOf(nav, ch));
  if (tile) openTarget(tile, { kind: 'video', id: vodId, at: Math.max(0, Math.floor(at)) });
}

/** "Find the VOD": the channel's Videos page in its tab. */
export async function findVod(nav: StatsNav, c: { key: string; login: string; name: string }): Promise<void> {
  const ch = await channelOf(nav, c);
  const tile = ch && (await tileOf(nav, ch));
  if (tile) tileState(tile.id).page = { kind: 'videos' };
}

/** A clip from the Clips list, over the channel's stream (or beside its chat). */
export async function playClip(nav: StatsNav, login: string, name: string, slug: string): Promise<void> {
  const ch = await channelOf(nav, { key: '', login, name });
  const tile = ch && (await tileOf(nav, ch));
  if (tile) openTarget(tile, { kind: 'clip', slug });
}
