// V114-25 VOD chapters: which one a second is in, the ticks on the bar, the rows of the list.
// V117-06 muted parts and V117-07 category marks on the bar.
// Pure; the player fetches them (player_chapters).

import type { Chapter } from '../../ipc/bindings/Chapter';
import type { MutedPart } from '../../ipc/bindings/MutedPart';
import { formatDate, formatTime } from '../../lib/format.ts';
import type { BarMark } from './seekMarks.ts';
import { clock } from './time.ts';

/** The chapter that holds second `t`: the last one that started at or before it. null before
 *  the first, or without any. `list` is in time order (the backend sorts). */
export function chapterAt(list: readonly Chapter[], t: number): Chapter | null {
  if (!list.length || !(t >= list[0].start)) return null;
  let lo = 0;
  let hi = list.length - 1;
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if (list[mid].start <= t) lo = mid;
    else hi = mid - 1;
  }
  return list[lo];
}

/** Where one chapter ends and the next begins: every start after the first, inside the video.
 *  A video with one chapter has no boundary to show. */
export function boundaries(list: readonly Chapter[], duration: number): number[] {
  return list.slice(1).map((c) => c.start).filter((s) => s > 0 && s < duration);
}

/** One row of the player menu's chapter list. */
export interface ChapterRow {
  time: string;
  text: string;
  art?: string;
  current: boolean;
  seek: () => void;
}

/** The rows, `now` marking the chapter the video is in. */
export function chapterRows(list: readonly Chapter[], now: number, seek: (t: number) => void): ChapterRow[] {
  const here = chapterAt(list, now);
  return list.map((c) => ({
    time: clock(c.start),
    text: c.detail ? `${c.title} · ${c.detail}` : c.title,
    art: c.art ?? undefined,
    current: c === here,
    seek: () => seek(c.start),
  }));
}

/** V117-06 Where a stretch sits on the bar, as fractions of its width; null when nothing of it is
 *  inside the video. */
export function barSpan(start: number, length: number, duration: number): { left: number; width: number } | null {
  if (!(duration > 0) || !(length > 0) || !Number.isFinite(start)) return null;
  const a = Math.min(1, Math.max(0, start / duration));
  const b = Math.min(1, Math.max(0, (start + length) / duration));
  return b > a ? { left: a, width: b - a } : null;
}

/** V117-06 The muted parts as stretches of the bar, in order. */
export function mutedSpans(parts: readonly MutedPart[], duration: number): { left: number; width: number }[] {
  return parts.map((p) => barSpan(p.start, p.length, duration)).filter((s) => s !== null);
}

/** V117-07 A category change on the bar: its icon (box art, else a game pad) and its hover text. */
export interface ChapterMark extends BarMark {
  art: string | null;
  /** V117-15 A game change (gamepad, "Category:"); false for a named moment (flag, "Moment:"). */
  game: boolean;
  /** The wall-clock time it happened, "2026/12/19 21:04"; empty when the start isn't known. */
  when: string;
}

/** V117-07 One mark per category change inside the video; the first chapter is where it starts,
 *  not a change. `startedAt` (RFC 3339) is the broadcast's start, for the wall-clock time. */
export function chapterMarks(list: readonly Chapter[], duration: number, startedAt: string | null): ChapterMark[] {
  const t0 = startedAt ? Date.parse(startedAt) : Number.NaN;
  return list.slice(1).flatMap((c, i) =>
    c.start > 0 && c.start < duration
      ? [
          {
            id: i,
            t: c.start,
            kind: 'category',
            text: `${c.game ? 'Category' : 'Moment'}: ${c.title}`,
            art: c.art,
            game: c.game,
            when: Number.isFinite(t0) ? `${formatDate(new Date(t0 + c.start * 1000))} ${formatTime(new Date(t0 + c.start * 1000))}` : '',
          },
        ]
      : [],
  );
}

/** V117-07 Where the hover tip's centre goes (px from the bar's left): under the pointer, but
 *  held so the whole tip (the storyboard picture included) stays between the bar's edges.
 *  A tip wider than the bar sits in the middle. */
export function tipCentre(x: number, bar: number, tip: number): number {
  if (!(bar > 0)) return 0;
  const half = Math.max(0, tip) / 2;
  if (half * 2 >= bar) return bar / 2;
  return Math.min(Math.max(x, half), bar - half);
}
