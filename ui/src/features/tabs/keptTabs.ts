// V114-M52 The last few tabs shown stay in the page out of sight ("asleep"), so switching back
// builds nothing: no stream plays or loads in them, their chats stay joined and drawn. Each
// switch that tore down and rebuilt a tab view left Chromium's DOM heap a little bigger.
// The tab playing out of sight (V102-15, `held`) is kept as before and doesn't count here.
// Plain functions so they can be tested.

/** Tabs kept asleep besides the one shown and the one playing out of sight. */
export const ASLEEP_MAX = 2;

export interface Kept {
  /** Tabs shown before, most recent first: what was kept after the last switch. */
  recent: readonly string[];
  /** The tab on screen, `null` for a view like home or settings. */
  shown: string | null;
  /** The tab playing out of sight (V102-15). */
  held: string | null;
  /** The tab may stay: open, not in its own window, not left out of the bar, nothing in it that can't sleep. */
  ok: (tab: string) => boolean;
  max?: number;
}

/** The tabs kept now, most recent first: up to `max` besides the held one, which is in the list
 *  when it was shown before but doesn't count. A tab that drops out comes back only when shown. */
export function keptTabs(k: Kept): string[] {
  const max = k.max ?? ASLEEP_MAX;
  const out: string[] = [];
  let n = 0;
  for (const id of k.recent) {
    if (id === k.shown || out.includes(id) || !k.ok(id)) continue;
    if (id !== k.held) {
      if (n >= max) continue;
      n++;
    }
    out.push(id);
  }
  return out;
}

/** What is kept after a switch from `from` to `k.shown`: the tab left goes first. */
export function afterSwitch(k: Kept, from: string | null): string[] {
  return keptTabs({ ...k, recent: from && from !== k.shown ? [from, ...k.recent] : k.recent });
}

/** Feed tiles and a chat replaying a VOD don't sleep: what they follow is gone while asleep (feeds'
 *  own lists aren't checked for it). Such a tab is torn down when left, as before. */
export function canSleep(tiles: readonly { id: string; feed: string | null }[], replaying: (tile: string) => boolean): boolean {
  return tiles.every((t) => !t.feed && !replaying(t.id));
}
