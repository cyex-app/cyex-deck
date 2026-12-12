// V115-02 "Sort tabs" in the tab bar's menu: reads the bar, sorts it once, saves the new order the
// way a drag does (one Move per tab that has to change) and offers Undo for 10 seconds.

import type { Tab } from '../../ipc/bindings/Tab';
import { settings } from '../../lib/settings.svelte';
import { toast } from '../../lib/toast.svelte';
import { applyOrder, type OrderIo, restoreOrder, snapshot, type SortMode, sortedIds, type SortTab } from './tabSort';
import { label, tabs, tiles } from './tabs.svelte';

/** How long "Tabs sorted" keeps its Undo. */
const UNDO_MS = 10_000;

/** The viewers of the most watched live channel in the tab; `null` offline, in reruns and when unknown. */
function viewersOf(tab: Tab): number | null {
  let best: number | null = null;
  for (const tile of tiles(tab)) {
    const stream = tile.feed ? undefined : tabs.live[tile.channel.id]?.stream;
    if (stream && !stream.rerun) best = Math.max(best ?? 0, stream.viewers);
  }
  return best;
}

const rows = (): SortTab[] => tabs.list.map((t) => ({ id: t.id, name: label(t), group: t.group ?? null, pinned: !!t.pinned, viewers: viewersOf(t) }));

/** The saved bar, moved one tab at a time like a drag (the group a tab is in stays). */
const io: OrderIo = {
  ids: () => snapshot(tabs.list),
  move: async (tab, before) => void (await tabs.apply({ op: 'move', tab, before, group: tabs.tab(tab)?.group ?? null })),
};

/** Sorts the bar once (a snapshot of now, not a rule). Does nothing while tabs are locked or when the order would not change. */
export async function sortTabs(mode: SortMode): Promise<void> {
  if (settings.v.appearance.tabLock) return;
  const was = snapshot(tabs.list);
  const want = sortedIds(rows(), mode);
  if (want.join('\n') === was.join('\n')) return;
  await applyOrder(want, io);
  if (snapshot(tabs.list).join('\n') === was.join('\n')) return;
  // The key makes a second sort replace the toast: its Undo goes back one step, to the order before that sort.
  toast.info('Tabs sorted', { key: 'tabs.sort', ms: UNDO_MS, action: { label: 'Undo', run: () => void undoSort(was) } });
}

/** Puts the order of `was` back: closed tabs stay closed, tabs opened since go behind. */
async function undoSort(was: string[]): Promise<void> {
  if (settings.v.appearance.tabLock) return;
  await applyOrder(restoreOrder(was, snapshot(tabs.list)), io);
}
