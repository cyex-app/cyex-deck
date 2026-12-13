// V115-ST12 The Milestones page's texts and groups. V115-ST22 Grouped (Overall, Channels,
// Categories) so the page stays short as they pile up; each group shows its first few.
// V115-ST27 Groups fold (remembered on this PC), and Channels splits into watch time and messages.

import { formatNumber } from '../../lib/format.ts';
import type { WatchAbout, WatchNext } from '../../ipc/stats.ts';
import { formatWatch } from './format.ts';

type Progress = Pick<WatchNext, 'have' | 'need' | 'unit'>;

/** "87h 20m of 100h", "5 of 7 days", "870 of 1.000 messages". */
export function progressText(n: Progress): string {
  if (n.unit === 'secs') return `${formatWatch(n.have)} of ${formatWatch(n.need)}`;
  const noun = n.unit === 'days' ? 'days' : 'messages';
  return `${formatNumber(n.have)} of ${formatNumber(n.need)} ${noun}`;
}

/** 0 to 100. */
export function progress(n: Progress): number {
  if (!(n.need > 0)) return 0;
  return Math.min(100, Math.max(0, (n.have / n.need) * 100));
}

export type MilestoneGroup = 'overall' | 'channels' | 'categories';

export const GROUPS: readonly { value: MilestoneGroup; label: string }[] = [
  { value: 'overall', label: 'Overall' },
  { value: 'channels', label: 'Channels' },
  { value: 'categories', label: 'Categories' },
];

/** Rows (or channels) a group shows before "Show all". */
export const FIRST = 5;

export function groupOf(a: WatchAbout): MilestoneGroup {
  if (a.kind === 'channel' || a.kind === 'chatChannel') return 'channels';
  if (a.kind === 'category') return 'categories';
  return 'overall';
}

/** Splits into the groups, keeping the order (nearest or newest first). */
export function byGroup<T extends { about: WatchAbout }>(items: readonly T[]): Record<MilestoneGroup, T[]> {
  const out: Record<MilestoneGroup, T[]> = { overall: [], channels: [], categories: [] };
  for (const m of items) out[groupOf(m.about)].push(m);
  return out;
}

/** V115-ST27 A list inside a group: one kind of milestone, so the value column means one thing
 *  down the list. `label` is null when the group has one list (Overall, Categories). */
export interface MilestoneList<T> {
  key: string;
  label: string | null;
  items: T[];
}

/** V115-ST27 Channels split into watch time and messages (fixed order); the other groups stay one
 *  list. `byProgress` (Next up): nearest first; else the order given (Reached: newest first). */
export function groupLists<T extends { about: WatchAbout } & Partial<Progress>>(
  items: readonly T[],
  group: MilestoneGroup,
  byProgress: boolean,
): MilestoneList<T>[] {
  const sorted = byProgress ? [...items].sort((a, b) => progress(b as Progress) - progress(a as Progress)) : [...items];
  if (group !== 'channels') return sorted.length ? [{ key: group, label: null, items: sorted }] : [];
  const lists: MilestoneList<T>[] = [
    { key: 'watch', label: 'Watch time', items: sorted.filter((m) => m.about.kind === 'channel') },
    { key: 'messages', label: 'Messages', items: sorted.filter((m) => m.about.kind === 'chatChannel') },
  ];
  return lists.filter((l) => l.items.length);
}

/** V115-ST27 Which groups are folded, per list (`next:channels`, `reached:overall`), remembered on
 *  this PC like the Settings sidebar's groups. UI state, not stats data. */
const FOLD_KEY = 'cyex.statsMilestoneGroups';

type Store = Pick<Storage, 'getItem' | 'setItem'>;
const local = (): Store | null => (typeof localStorage === 'undefined' ? null : localStorage);

/** Anything unreadable counts as none folded. */
export function readFolded(store: Store | null = local()): string[] {
  try {
    const v: unknown = JSON.parse(store?.getItem(FOLD_KEY) ?? '[]');
    return Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string') : [];
  } catch {
    return [];
  }
}

export function saveFolded(folded: readonly string[], store: Store | null = local()): void {
  try {
    store?.setItem(FOLD_KEY, JSON.stringify(folded));
  } catch {
    // Not remembered; the fold holds until the page closes.
  }
}

export function toggleFolded(folded: readonly string[], id: string): string[] {
  return folded.includes(id) ? folded.filter((g) => g !== id) : [...folded, id];
}

/** "Channels" open, "Channels · 4" folded. */
export function groupHead(label: string, count: number, folded: boolean): string {
  return folded ? `${label} · ${formatNumber(count)}` : label;
}

const n = (v: number) => formatNumber(v);

/** What was reached, without who: "100 hours", "30 days", "1.000 messages". */
export function stepText(a: WatchAbout): string {
  if (a.kind === 'streak') return `${n(a.step)} days`;
  if (a.kind === 'chatAll' || a.kind === 'chatChannel') return `${n(a.step)} messages`;
  return `${n(a.step)} hours`;
}

/** The left column of an Overall row. */
export function overallLabel(a: WatchAbout): string {
  if (a.kind === 'streak') return 'Days in a row';
  if (a.kind === 'chatAll') return 'Messages sent';
  return 'Hours watched';
}

/** The whole line, for tooltips: "100 hours with xiaoyou (小有)". `who`: how the channel shows. */
export function milestoneTitle(a: WatchAbout, who: string): string {
  switch (a.kind) {
    case 'all':
      return `${n(a.step)} hours watched`;
    case 'streak':
      return `${n(a.step)} days in a row`;
    case 'chatAll':
      return `${n(a.step)} messages sent`;
    case 'channel':
      return `${n(a.step)} hours with ${who}`;
    case 'chatChannel':
      return `${n(a.step)} messages in ${who}'s chat`;
    default:
      return `${n(a.step)} hours of ${a.category ?? 'No category'}`;
  }
}
