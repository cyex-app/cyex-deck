// V114-25 VOD chapters: which one a second is in, the ticks on the bar, the rows of the list.
// Pure; the player fetches them (player_chapters).

import type { Chapter } from '../../ipc/bindings/Chapter';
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
