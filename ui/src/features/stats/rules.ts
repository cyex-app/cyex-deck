// V115-ST3/ST4 What the page measures at all: stats on, watch time on, the kind counted, the
// channel not excluded. Rust checks the same again (ST2).

import type { StatsSettings, WatchKind } from '../../ipc/stats.ts';

export const STATS_DEFAULTS: StatsSettings = {
  enabled: false,
  watchTime: true,
  streamParts: true,
  chat: true,
  milestones: 'card',
  countHeard: true,
  countVods: true,
  countClips: true,
  keep: 'forever',
  excluded: [],
};

export const MAX_EXCLUDED = 500;

/** By id when both have one, else by login (clips before their id is known). */
export function isExcluded(list: readonly { id: string; login: string }[], channel: { id: string | null; login: string }): boolean {
  const login = channel.login.toLowerCase();
  return list.some((c) => (channel.id && c.id ? c.id === channel.id : c.login.toLowerCase() === login));
}

export function kindCounted(p: StatsSettings, kind: WatchKind): boolean {
  if (!p.enabled || !p.watchTime) return false;
  return kind === 'live' || (kind === 'vod' ? p.countVods : p.countClips);
}

/** Measure this player at all. */
export function measured(p: StatsSettings, kind: WatchKind, channel: { id: string | null; login: string }): boolean {
  return kindCounted(p, kind) && !isExcluded(p.excluded, channel);
}

/** V115-ST3 Seen on screen: picture in picture always (even with the window minimised), else
 *  the window shows and the player has a size. */
export function seen(hidden: boolean, sized: boolean, pip: boolean): boolean {
  return pip || (!hidden && sized);
}
