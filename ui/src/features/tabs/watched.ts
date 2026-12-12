// V114-34 Watched categories: a live channel whose current category is on the list gets a star on its
// tab. A stream carries its category's name, not an id, so the match is by name (any case).

import type { HiddenCategory } from '../../ipc/bindings/HiddenCategory';

const key = (s: string) => s.trim().toLowerCase();

/** Whether `game` (a live stream's category name) is on the list. */
export function isWatched(list: readonly HiddenCategory[], game: string | null | undefined): boolean {
  if (!game || !list.length) return false;
  const k = key(game);
  return !!k && list.some((c) => key(c.name) === k);
}

/** The first watched category among the tiles' live streams (the name to show), if any. */
export function watchedIn(list: readonly HiddenCategory[], games: ReadonlyArray<string | null | undefined>): string | null {
  return games.find((g): g is string => isWatched(list, g)) ?? null;
}

/** The list with `cat` added (no duplicates by id or name, newest last, capped). */
export function withWatched(list: readonly HiddenCategory[], cat: HiddenCategory, max = 100): HiddenCategory[] {
  if (!cat.id || list.some((c) => c.id === cat.id || key(c.name) === key(cat.name))) return [...list];
  return [...list, { id: cat.id, name: cat.name }].slice(-max);
}

export const withoutWatched = (list: readonly HiddenCategory[], id: string): HiddenCategory[] => list.filter((c) => c.id !== id);
