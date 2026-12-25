// V118-92 The preview while Tab goes through matches: the pick in the middle, what the next Tabs
// bring to its right and the ones before to its left. Goes round without an end, as Tab does.

/** Pictures shown at once, the pick included. */
export const STRIP = 5;
/** Matches one Tab cycle goes through. */
export const TAB_LIMIT = 300;

/** Steps from the pick to each place shown, left to right. Fewer matches than places: each once,
 *  so the pick then sits a little left of the middle. */
export function stripSteps(count: number, places = STRIP): number[] {
  const n = Math.min(count, places);
  const left = Math.floor((n - 1) / 2);
  return Array.from({ length: n }, (_, i) => i - left);
}

/** The index `step` places on, round the end. */
export function wrap(index: number, step: number, count: number): number {
  return (((index + step) % count) + count) % count;
}
