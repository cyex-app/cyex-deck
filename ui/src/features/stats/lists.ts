// V115-ST8/ST9 Searching and sorting the channel and category lists (Rust gives them unsorted),
// and the small texts their rows show.

import type { WatchCategoryRow, WatchChannelRow } from '../../ipc/stats.ts';

export type ChannelSort = 'most' | 'name' | 'last' | 'days';
export type CategorySort = 'most' | 'name' | 'last';

export const CHANNEL_SORTS: readonly { value: ChannelSort; label: string }[] = [
  { value: 'most', label: 'Most watched' },
  { value: 'name', label: 'Name' },
  { value: 'last', label: 'Last watched' },
  { value: 'days', label: 'Most days' },
];

export const CATEGORY_SORTS: readonly { value: CategorySort; label: string }[] = [
  { value: 'most', label: 'Most watched' },
  { value: 'name', label: 'Name' },
  { value: 'last', label: 'Last watched' },
];

const NO_CATEGORY = 'No category';

export const categoryName = (name: string | null): string => name || NO_CATEGORY;

/** "JC" for "Just Chatting", "V" for "VALORANT", "?" for none. */
export function initials(name: string | null): string {
  const words = (name ?? '').split(/[\s:\-–]+/).filter((w) => /[\p{L}\p{N}]/u.test(w));
  if (!words.length) return '?';
  return words
    .slice(0, 2)
    .map((w) => [...w.replace(/^[^\p{L}\p{N}]+/u, '')][0] ?? '')
    .join('')
    .toUpperCase();
}

const byName = (a: string, b: string) => a.localeCompare(b, undefined, { sensitivity: 'base' });

export function sortChannels(rows: readonly WatchChannelRow[], sort: ChannelSort, query = ''): WatchChannelRow[] {
  const q = query.trim().toLowerCase();
  const list = q ? rows.filter((r) => r.name.toLowerCase().includes(q) || r.login.toLowerCase().includes(q)) : [...rows];
  const cmp: Record<ChannelSort, (a: WatchChannelRow, b: WatchChannelRow) => number> = {
    most: (a, b) => b.secs - a.secs || byName(a.name, b.name),
    name: (a, b) => byName(a.name, b.name),
    last: (a, b) => b.lastMs - a.lastMs || byName(a.name, b.name),
    days: (a, b) => b.days - a.days || b.secs - a.secs,
  };
  return list.sort(cmp[sort]);
}

export function sortCategories(rows: readonly WatchCategoryRow[], sort: CategorySort, query = ''): WatchCategoryRow[] {
  const q = query.trim().toLowerCase();
  const list = q ? rows.filter((r) => categoryName(r.name).toLowerCase().includes(q)) : [...rows];
  const cmp: Record<CategorySort, (a: WatchCategoryRow, b: WatchCategoryRow) => number> = {
    most: (a, b) => b.secs - a.secs || byName(categoryName(a.name), categoryName(b.name)),
    name: (a, b) => byName(categoryName(a.name), categoryName(b.name)),
    last: (a, b) => b.lastMs - a.lastMs,
  };
  return list.sort(cmp[sort]);
}

/** A bar's width in percent of the biggest value; a value above 0 shows at least a sliver. */
export function barWidth(value: number, max: number): number {
  if (!(max > 0) || !(value > 0)) return 0;
  return Math.max(1.5, Math.min(100, (value / max) * 100));
}

/** "+3" for chips past the first four. */
export const moreText = (n: number): string => (n > 0 ? `+${n}` : '');
