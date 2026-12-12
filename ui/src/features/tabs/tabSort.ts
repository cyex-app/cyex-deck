// V115-02 One-click sorts of the tab bar (right-click menu → Sort tabs), and putting the old order
// back. Pure: the store, the toast and the saving are handed in (sortAct.ts), so the order rules run
// without a window.

export type SortMode = 'az' | 'za' | 'live' | 'viewers';

export interface SortTab {
  id: string;
  /** The name the bar shows (the alias, or the channel names). */
  name: string;
  group: string | null;
  pinned: boolean;
  /** Viewers while the tab's channel is live; `null` offline or unknown. */
  viewers: number | null;
}

const byName = (a: SortTab, b: SortTab) => a.name.localeCompare(b.name, undefined, { numeric: true, sensitivity: 'base' });

const ORDER: Record<SortMode, (a: SortTab, b: SortTab) => number> = {
  az: byName,
  za: (a, b) => byName(b, a),
  live: (a, b) => Number(a.viewers === null) - Number(b.viewers === null),
  // Offline behind; the live ones by viewers. Equal counts keep their order (the sort is stable).
  viewers: (a, b) => (a.viewers === null || b.viewers === null ? Number(a.viewers === null) - Number(b.viewers === null) : b.viewers - a.viewers),
};

/**
 * The bar's order after a sort. Pinned tabs keep their place, a group stays where it is and its
 * tabs sort among themselves, and the loose tabs sort among the places loose tabs had (a group
 * between two of them stays between). Rust keeps pinned tabs in front and a group's tabs together
 * anyway; sorting inside those slots makes the result what the sort says.
 */
export function sortedIds(list: SortTab[], mode: SortMode): string[] {
  const cmp = ORDER[mode];
  const buckets = new Map<string, SortTab[]>();
  for (const t of list) {
    if (t.pinned) continue;
    const key = t.group ?? '';
    buckets.set(key, [...(buckets.get(key) ?? []), t]);
  }
  for (const [key, tabs] of buckets) buckets.set(key, [...tabs].sort(cmp));
  const next = new Map<string, number>();
  return list.map((t) => {
    if (t.pinned) return t.id;
    const key = t.group ?? '';
    const at = next.get(key) ?? 0;
    next.set(key, at + 1);
    return buckets.get(key)![at].id;
  });
}

/** The order the bar is in now, to put back with `restoreOrder`. */
export const snapshot = (list: { id: string }[]): string[] => list.map((t) => t.id);

/** `before` without the tabs closed since, then the tabs opened since, in the order they have now. */
export function restoreOrder(before: string[], now: string[]): string[] {
  const here = new Set(now);
  const old = new Set(before);
  return [...before.filter((id) => here.has(id)), ...now.filter((id) => !old.has(id))];
}

/** The one move that brings `now` a step closer to `want`: the first tab out of place goes
 * before the tab that sits there. `null` when they match. Both hold the same ids. */
export function nextMove(now: string[], want: string[]): { tab: string; before: string } | null {
  const at = now.findIndex((id, i) => id !== want[i]);
  return at < 0 ? null : { tab: want[at], before: now[at] };
}

export interface OrderIo {
  /** The bar's ids in order, as saved now. */
  ids(): string[];
  /** Puts `tab` before `before`, in the group it is in, and saves. */
  move(tab: string, before: string): Promise<void>;
}

/**
 * Moves tabs one by one until the bar reads `want` (tabs that are gone meanwhile are skipped, tabs
 * that are new stay behind the rest). Stops when a move changed nothing, e.g. Rust refused it or
 * kept a pinned tab in front. `true` when the bar ended as asked.
 */
export async function applyOrder(want: string[], io: OrderIo): Promise<boolean> {
  for (let guard = want.length + 1; guard > 0; guard--) {
    const now = io.ids();
    const goal = restoreOrder(want, now);
    const step = nextMove(now, goal);
    if (!step) return true;
    await io.move(step.tab, step.before);
    if (io.ids().join('\n') === now.join('\n')) return false;
  }
  return false;
}
