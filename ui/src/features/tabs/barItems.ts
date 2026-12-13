// V115-T3 The tab bar's rows stay the same objects across a tab switch. A switch changes which
// tab is on screen, and the bar's list was built afresh from it: every row a new object, so
// every tab in the bar worked out its name, live state, unread mark, sound badge and tip again.
// Now only the two tabs whose `active` flips change. Plain functions so they can be tested.

import type { Tab } from '../../ipc/bindings/Tab';
import type { TabGroup } from '../../ipc/bindings/TabGroup';

export type BarItem = { kind: 'group'; group: TabGroup; count: number } | { kind: 'tab'; tab: Tab; color?: string };

function same(a: BarItem, b: BarItem): boolean {
  if (a.kind === 'tab' && b.kind === 'tab') return a.tab === b.tab && a.color === b.color;
  if (a.kind === 'group' && b.kind === 'group') return a.group === b.group && a.count === b.count;
  return false;
}

const keyOf = (i: BarItem) => (i.kind === 'tab' ? i.tab.id : `g:${i.group.id}`);

/** `next` with every row equal to one in `prev` (same tab or group object, same colour or count)
 *  swapped for that row; `prev` itself when nothing changed. */
export function reuseItems(prev: readonly BarItem[], next: BarItem[]): BarItem[] {
  if (!prev.length) return next;
  const old = new Map(prev.map((i) => [keyOf(i), i]));
  let all = prev.length === next.length;
  const out = next.map((n, i) => {
    const o = old.get(keyOf(n));
    const keep = o && same(o, n) ? o : n;
    if (keep !== prev[i]) all = false;
    return keep;
  });
  return all ? (prev as BarItem[]) : out;
}

/** `next`, or `prev` when it holds the same ids. */
export function sameSet<T>(prev: ReadonlySet<T>, next: Set<T>): Set<T> {
  if (prev.size !== next.size) return next;
  for (const v of next) if (!prev.has(v)) return next;
  return prev as Set<T>;
}
