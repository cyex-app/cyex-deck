// V115-ST17/ST20 The Stats page's lookup answers for the session, reactive: rows read them,
// effects ask (an ask writes state, so it never runs while a row renders).

import { SvelteMap } from 'svelte/reactivity';

import { type Found, makeLookups, type Resolvers } from './lookup';
import { type ChannelLike, channelAvatar, channelLabel, channelLogin, needsLookup } from './who';

const found = new SvelteMap<string, Found | null>();
const arts = new SvelteMap<string, string | null>();
const asks = makeLookups(found, arts);

export const lookups = {
  use: (r: Resolvers | null) => asks.use(r),
  /** In an effect: asks for the channels Rust has no name for. */
  want(list: Iterable<ChannelLike>): void {
    const keys: string[] = [];
    for (const c of list) if (needsLookup(c)) keys.push(c.key);
    if (keys.length) asks.channels(keys);
  },
  /** In an effect: asks for a category's box art. */
  wantArt: (name: string | null | undefined) => asks.art(name),
  label: (c: ChannelLike) => channelLabel(c, found.get(c.key)),
  avatar: (c: ChannelLike) => channelAvatar(c, found.get(c.key)),
  login: (c: ChannelLike) => channelLogin(c, found.get(c.key)),
  art: (name: string | null | undefined): string | null => (name ? (arts.get(name) ?? null) : null),
};
