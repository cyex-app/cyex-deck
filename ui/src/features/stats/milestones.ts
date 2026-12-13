// V115-ST12 The Milestones page's texts and groups. V115-ST22 Grouped (Overall, Channels,
// Categories) so the page stays short as they pile up: a channel's watch and chat milestones
// sit together under its picture, and each group shows its first few.

import { formatNumber } from '../../lib/format.ts';
import type { WatchAbout, WatchChannelRow, WatchNext } from '../../ipc/stats.ts';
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

/** One channel's next milestones: watch time first, then chat. */
export interface ChannelBundle<T> {
  key: string;
  channel: WatchChannelRow;
  items: T[];
}

/** Channel rows bundled per channel, in the order each channel first shows (its nearest). */
export function perChannel<T extends { about: WatchAbout }>(items: readonly T[]): ChannelBundle<T>[] {
  const out = new Map<string, ChannelBundle<T>>();
  for (const m of items) {
    const c = m.about.channel;
    if (!c) continue;
    const b = out.get(c.key) ?? { key: c.key, channel: c, items: [] };
    b.items.push(m);
    out.set(c.key, b);
  }
  const rank = (m: T) => (m.about.kind === 'channel' ? 0 : 1);
  return [...out.values()].map((b) => ({ ...b, items: [...b.items].sort((x, y) => rank(x) - rank(y)) }));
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
