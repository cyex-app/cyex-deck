// V115-ST5/ST6 Numbers, durations, days and ranges of the Stats view. Days are local
// "yyyy-mm-dd" from Rust and show as yyyy/mm/dd (3.1); times follow the Time format.

import { formatDate, formatNumber, formatTime } from '../../lib/format.ts';
import type { WatchRange } from '../../ipc/stats.ts';

const pad = (n: number) => String(n).padStart(2, '0');

/** Under 1 h "45m", under 100 h "12h 30m" ("12h" on the hour), from 100 h "1.234h". */
export function formatWatch(secs: number): string {
  if (!Number.isFinite(secs)) return '-';
  const mins = Math.floor(Math.max(0, secs) / 60);
  if (mins < 60) return `${mins}m`;
  const hours = Math.floor(mins / 60);
  if (hours >= 100) return `${formatNumber(hours)}h`;
  return mins % 60 ? `${hours}h ${mins % 60}m` : `${hours}h`;
}

/** "34 %"; a sliver over 0 is "<1 %". */
export function share(part: number, total: number): string {
  if (!(total > 0) || !(part > 0)) return '0 %';
  const p = (part / total) * 100;
  return p < 1 ? '<1 %' : `${Math.round(p)} %`;
}

/** A media position as a clock, hours always: 2410 → "0:40:10". */
export function clock(secs: number): string {
  if (!Number.isFinite(secs)) return '-';
  const s = Math.max(0, Math.floor(secs));
  return `${Math.floor(s / 3600)}:${pad(Math.floor((s % 3600) / 60))}:${pad(s % 60)}`;
}

/** Local "yyyy-mm-dd" of a moment. */
export function localDay(ms: number): string {
  const d = new Date(ms);
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

/** Local "yyyy-mm" of a moment. */
export function localMonth(ms: number): string {
  return localDay(ms).slice(0, 7);
}

/** "yyyy-mm-dd" as a local Date at 00:00, or null. */
export function dayDate(day: string): Date | null {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(day);
  if (!m) return null;
  const d = new Date(Number(m[1]), Number(m[2]) - 1, Number(m[3]));
  return Number.isNaN(d.getTime()) ? null : d;
}

/** "2026-12-13" → "2026/12/13". */
export function dayLabel(day: string): string {
  const d = dayDate(day);
  return d ? formatDate(d) : day;
}

export const WEEKDAYS = ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday', 'Sunday'] as const;

/** "Sunday" for a "yyyy-mm-dd". */
export function weekday(day: string): string {
  const d = dayDate(day);
  return d ? WEEKDAYS[(d.getDay() + 6) % 7] : '';
}

/** "2026-12" → "2026/12". */
export function monthLabel(month: string): string {
  return month.replace('-', '/');
}

/** "2026-12" moved by `by` months. */
export function shiftMonth(month: string, by: number): string {
  const [y, m] = month.split('-').map(Number);
  const i = y * 12 + (m - 1) + by;
  return `${Math.floor(i / 12)}-${pad((i % 12) + 1)}`;
}

/** A bar's month label, as a number like the dates (3.1): "2026-12" → "12". */
export function monthShort(month: string): string {
  return month.slice(5, 7);
}

/** A local hour as text in the Time format: 21 → "21:00". */
export function hourLabel(hour: number): string {
  return formatTime(new Date(2000, 0, 3, hour % 24, 0));
}

export type RangeKey = 'today' | 'days7' | 'days30' | 'year' | 'all';

export const RANGES: readonly { value: RangeKey; label: string }[] = [
  { value: 'today', label: 'Today' },
  { value: 'days7', label: '7 days' },
  { value: 'days30', label: '30 days' },
  { value: 'year', label: 'This year' },
  { value: 'all', label: 'All time' },
];

export function toRange(key: RangeKey): WatchRange {
  return { kind: key };
}

/** First local day a range covers; 7 and 30 days include today. `since` for all time. */
export function rangeStart(key: RangeKey, now: number, since: string | null): Date | null {
  const d = new Date(now);
  const day = (back: number) => new Date(d.getFullYear(), d.getMonth(), d.getDate() - back);
  switch (key) {
    case 'today':
      return day(0);
    case 'days7':
      return day(6);
    case 'days30':
      return day(29);
    case 'year':
      return new Date(d.getFullYear(), 0, 1);
    case 'all':
      return since ? dayDate(since) : null;
  }
}

/** The total cards' tooltips: "Since 00:00", "Since 2026/12/07". */
export function sinceTip(key: RangeKey, now: number, since: string | null): string {
  if (key === 'today') return `Since ${formatTime(new Date(2000, 0, 3, 0, 0))}`;
  const start = rangeStart(key, now, since);
  return start ? `Since ${formatDate(start)}` : '';
}

/** "1.204 uses", "1 use". */
export function plural(n: number, one: string, many = `${one}s`): string {
  return `${formatNumber(n)} ${n === 1 ? one : many}`;
}
