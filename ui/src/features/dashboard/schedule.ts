// V114-20 The schedule editor's pure parts: reading and writing times in the viewer's own
// time zone (dates yyyy/mm/dd, 24-hour clock), lengths, and the fields Rust takes.

import type { DashSegment } from '../../ipc/bindings/DashSegment';
import type { DashSegmentEdit } from '../../ipc/bindings/DashSegmentEdit';
import type { DashVacationEdit } from '../../ipc/bindings/DashVacationEdit';
import { formatDate, formatTime } from '../../lib/format.ts';

export const TITLE_MAX = 140;
export const MIN_MINUTES = 30;
export const MAX_MINUTES = 1380;

const WEEKDAYS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];

/** The viewer's IANA zone, e.g. `Europe/Berlin`; UTC when the system hides it. */
export function localZone(): string {
  try {
    return Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC';
  } catch {
    return 'UTC';
  }
}

/** `2026/12/14` (also with - or .) as a local date; null when it isn't a real day. */
export function parseDay(text: string): { y: number; m: number; d: number } | null {
  const m = /^(\d{4})[/.-](\d{1,2})[/.-](\d{1,2})$/.exec(text.trim());
  if (!m) return null;
  const [y, mo, d] = [Number(m[1]), Number(m[2]), Number(m[3])];
  const probe = new Date(y, mo - 1, d);
  return probe.getFullYear() === y && probe.getMonth() === mo - 1 && probe.getDate() === d ? { y, m: mo, d } : null;
}

/** `18:30` or `9:05` as a 24-hour clock time; null otherwise. */
export function parseClock(text: string): { h: number; min: number } | null {
  const m = /^(\d{1,2}):(\d{2})$/.exec(text.trim());
  if (!m) return null;
  const [h, min] = [Number(m[1]), Number(m[2])];
  return h < 24 && min < 60 ? { h, min } : null;
}

/** The instant of a day and a clock time in the viewer's zone; null when either is unreadable. */
export function localInstant(day: string, clock: string): Date | null {
  const d = parseDay(day);
  const c = parseClock(clock);
  return d && c ? new Date(d.y, d.m - 1, d.d, c.h, c.min) : null;
}

/** A day and a clock time for the boxes, from an RFC 3339 instant. */
export function boxes(iso: string): { day: string; clock: string } {
  const d = new Date(iso);
  return { day: formatDate(d), clock: formatTime(d, { clock: 'h24' }) };
}

/** Minutes between a segment's start and end; null when it has no end. */
export function minutes(s: Pick<DashSegment, 'startTime' | 'endTime'>): number | null {
  if (!s.endTime) return null;
  const n = Math.round((Date.parse(s.endTime) - Date.parse(s.startTime)) / 60_000);
  return Number.isFinite(n) && n > 0 ? n : null;
}

/** "2h", "1h 30m", "45m" from minutes. */
export function lengthText(min: number): string {
  const h = Math.floor(min / 60);
  const m = min % 60;
  if (!h) return `${m}m`;
  return m ? `${h}h ${m}m` : `${h}h`;
}

/** "2h", "1h30", "1h 30m", "90m" or a bare number of minutes, as minutes; null if unreadable. */
export function parseLength(text: string): number | null {
  const t = text.trim().toLowerCase().replace(/\s+/g, '');
  if (!t) return null;
  if (/^\d+$/.test(t)) return Number(t);
  const m = /^(?:(\d+)h)?(?:(\d+)m?)?$/.exec(t);
  if (!m || (m[1] === undefined && m[2] === undefined)) return null;
  return Number(m[1] ?? 0) * 60 + Number(m[2] ?? 0);
}

/** "Mon 2026/12/14 18:00" in the viewer's zone. */
export function startText(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return '';
  return `${WEEKDAYS[d.getDay()]} ${formatDate(d)} ${formatTime(d, { clock: 'h24' })}`;
}

/** "Mon 2026/12/14 18:00 – 22:00 (4h)"; the end shows its date when it's another day. */
export function whenText(s: Pick<DashSegment, 'startTime' | 'endTime'>): string {
  const start = startText(s.startTime);
  if (!s.endTime) return start;
  const a = new Date(s.startTime);
  const b = new Date(s.endTime);
  if (Number.isNaN(b.getTime())) return start;
  const end = a.toDateString() === b.toDateString() ? formatTime(b, { clock: 'h24' }) : `${formatDate(b)} ${formatTime(b, { clock: 'h24' })}`;
  const len = minutes(s);
  return `${start} – ${end}${len ? ` (${lengthText(len)})` : ''}`;
}

export interface SegmentForm {
  title: string;
  categoryId: string;
  day: string;
  clock: string;
  length: string;
  recurring: boolean;
}

/** The first thing wrong with the form, as a short line; null when it can be saved. */
export function formProblem(f: SegmentForm): string | null {
  if (f.title.trim().length > TITLE_MAX) return `The title can have up to ${TITLE_MAX} characters.`;
  if (!localInstant(f.day, f.clock)) return 'Start: a date as 2026/12/14 and a time as 18:00.';
  const len = parseLength(f.length);
  if (len === null) return 'Length: like 2h, 1h 30m or 90m.';
  if (len < MIN_MINUTES || len > MAX_MINUTES) return 'A stream lasts 30 minutes to 23 hours.';
  return null;
}

/** What Rust takes for a new stream (all fields) or a change (only what changed from `was`). */
export function toEdit(f: SegmentForm, zone: string, was: DashSegment | null): DashSegmentEdit {
  const start = localInstant(f.day, f.clock);
  const len = parseLength(f.length) ?? MIN_MINUTES;
  const base: DashSegmentEdit = {
    title: f.title.trim(),
    categoryId: f.categoryId,
    startTime: start ? start.toISOString() : null,
    timezone: zone,
    duration: len,
    isRecurring: f.recurring,
    isCanceled: null,
  };
  if (!was) return base;
  const wasStart = Date.parse(was.startTime);
  return {
    ...base,
    title: base.title === was.title ? null : base.title,
    categoryId: f.categoryId === (was.category?.id ?? '') ? null : f.categoryId,
    startTime: start && start.getTime() === wasStart ? null : base.startTime,
    duration: len === minutes(was) ? null : len,
    // The zone only matters with a new start.
    timezone: start && start.getTime() !== wasStart ? zone : null,
    isRecurring: null,
  };
}

/** Whether a change has anything in it. */
export function changed(e: DashSegmentEdit): boolean {
  return [e.title, e.categoryId, e.startTime, e.duration].some((v) => v !== null && v !== undefined);
}

/** The vacation's first and last day for the boxes (the end shown is the last full day). */
export function vacationBoxes(v: { startTime: string; endTime: string }): { from: string; to: string } {
  const end = new Date(Date.parse(v.endTime) - 60_000);
  return { from: formatDate(new Date(v.startTime)), to: formatDate(end) };
}

/** Vacation from the start of the first day to the end of the last (local), or a line why not. */
export function vacationEdit(from: string, to: string, zone: string): DashVacationEdit | string {
  const a = parseDay(from);
  const b = parseDay(to);
  if (!a || !b) return 'Pick the first and the last day as 2026/12/20.';
  const start = new Date(a.y, a.m - 1, a.d);
  const end = new Date(b.y, b.m - 1, b.d + 1);
  if (end <= start) return 'The last day can’t be before the first.';
  if (end.getTime() < Date.now()) return 'That vacation is already over.';
  return { startTime: start.toISOString(), endTime: end.toISOString(), timezone: zone };
}

/** A new stream's starting boxes: tomorrow, 18:00, two hours. */
export function blankForm(now = new Date()): SegmentForm {
  const d = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1, 18, 0);
  return { title: '', categoryId: '', day: formatDate(d), clock: '18:00', length: '2h', recurring: false };
}

/** The form for a stream that exists. */
export function formOf(s: DashSegment): SegmentForm {
  const b = boxes(s.startTime);
  const len = minutes(s);
  return {
    title: s.title,
    categoryId: s.category?.id ?? '',
    day: b.day,
    clock: b.clock,
    length: lengthText(len ?? 120),
    recurring: s.isRecurring,
  };
}
