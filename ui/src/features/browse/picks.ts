// H3 The channels picked for multi-view. Pure; the state is in `open.svelte.ts`.

/** H3 Same cap as Rust's `MAX_MULTI`: a 3 by 3 grid. */
export const MAX_PICKED = 9;

/** Picks `c`, or takes it out again; `null` when the list is full. */
export function toggled<T extends { id: string }>(list: readonly T[], c: T): T[] | null {
  if (list.some((x) => x.id === c.id)) return list.filter((x) => x.id !== c.id);
  return list.length >= MAX_PICKED ? null : [...list, c];
}

/** V118-83 Whether an open tab with `there` tiles takes `fresh` more. */
export const fits = (there: number, fresh: number): boolean => there + fresh <= MAX_PICKED;

/** V118-83 "Room for 2 more.", "It is full." */
export function roomText(there: number): string {
  const left = Math.max(0, MAX_PICKED - there);
  return left ? `Room for ${left} more.` : 'It is full.';
}
