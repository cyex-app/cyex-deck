// V118-83 "Add a channel here" with several channels at once: the list so far and the tab's limit.

import { MAX_TILES } from './together.ts';

/** The channels taken so far plus the one in the field, each once. */
export function addedList<T extends { id: string }>(taken: readonly T[], more: T | null): T[] {
  return !more || taken.some((c) => c.id === more.id) ? [...taken] : [...taken, more];
}

/** V118-90 Whether the channels can go in: a name still in the field that isn't one yet (its lookup
 *  runs, or it found none or several) holds them back, so it never gets left out unseen. */
export function canAdd(all: number, known: number, over: string, text: string, found: boolean): boolean {
  return known < all && !over && (found || !text.trim());
}

/** Why `count` channels (`known` of them in the tab already) don't fit a tab with `there` tiles;
 *  empty when they do. One channel is never held back, as before. */
export function tooMany(there: number, count: number, known: number): string {
  if (count < 2 || there + count - known <= MAX_TILES) return '';
  const left = Math.max(0, MAX_TILES - there);
  return `A tab holds ${MAX_TILES} channels. Room for ${left} more.`;
}
