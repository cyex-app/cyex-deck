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

export interface OrderIo {
  /** The bar's ids in order, as saved now. */
  ids(): string[];
  /** Saves the bar in this order as one edit (Rust's `order`: each tab stays in its group, pins stay in front). */
  order(ids: string[]): Promise<void>;
}

/**
 * V115-P1 Saves the bar as `want` in one edit (tabs that are gone meanwhile are skipped, tabs that
 * are new stay behind the rest). Sends nothing when the bar already reads that way. `true` when the
 * bar ended as asked (Rust keeps a pinned tab in front, say).
 */
export async function applyOrder(want: string[], io: OrderIo): Promise<boolean> {
  const now = io.ids();
  const goal = restoreOrder(want, now);
  if (goal.join('\n') === now.join('\n')) return true;
  await io.order(goal);
  return io.ids().join('\n') === goal.join('\n');
}
