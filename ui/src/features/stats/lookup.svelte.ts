// V115-ST17/ST20 The Stats page's lookup answers for the session, reactive: rows read them,
// effects ask (an ask writes state, so it never runs while a row renders).

import { SvelteMap, SvelteSet } from 'svelte/reactivity';

import { type Found, makeLookups, type Resolvers } from './lookup';
import { type ChannelLike, channelAvatar, channelLabel, channelLogin, needsLookup } from './who';

const found = new SvelteMap<string, Found | null>();
const arts = new SvelteMap<string, string | null>();
/** V115-ST27 Pictures that failed to load this session (an expired or changed URL). */
const broken = new SvelteSet<string>();
const isBroken = (url: string) => broken.has(url);
const asks = makeLookups(found, arts);

export const lookups = {
  use: (r: Resolvers | null) => asks.use(r),
  /** In an effect: asks for the channels Rust has no name for, and with `picture` (V115-ST27)
   *  those it has no working picture for. Once per id per session. */
  want(list: Iterable<ChannelLike>, picture = false): void {
    const keys: string[] = [];
    for (const c of list) if (needsLookup(c, picture, isBroken)) keys.push(c.key);
    if (keys.length) asks.channels(keys);
  },
  /** V115-ST27 A picture didn't load: skip it from now on (the row asks the lookup instead). */
  failed(url: string): void {
    if (url && !broken.has(url)) broken.add(url);
  },
  /** In an effect: asks for a category's box art. */
  wantArt: (name: string | null | undefined) => asks.art(name),
  label: (c: ChannelLike) => channelLabel(c, found.get(c.key)),
  avatar: (c: ChannelLike) => channelAvatar(c, found.get(c.key), isBroken),
  login: (c: ChannelLike) => channelLogin(c, found.get(c.key)),
  art: (name: string | null | undefined): string | null => (name ? (arts.get(name) ?? null) : null),
};
