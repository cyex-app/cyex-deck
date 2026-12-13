// V115-ST7 A day's 24-hour strip: each piece drawn where it happened, in local time. A 23 or
// 25 hour day (DST) is as long as it was.

import { formatTime } from '../../lib/format.ts';
import type { WatchPiece } from '../../ipc/stats.ts';
import { dayDate } from './format.ts';
import { categoryName } from './lists.ts';

export interface StripPiece {
  key: string;
  left: number;
  width: number;
  kind: WatchPiece['kind'];
  tip: string;
}

/** Local midnight to the next local midnight of a "yyyy-mm-dd", in ms. */
export function dayBounds(day: string): [number, number] | null {
  const d = dayDate(day);
  if (!d) return null;
  const next = new Date(d.getFullYear(), d.getMonth(), d.getDate() + 1);
  return [d.getTime(), next.getTime()];
}

/** `label`: how a piece's channel shows (the page's `showName` and lookups). */
export function stripPieces(day: string, pieces: readonly WatchPiece[], label: (p: WatchPiece) => string = (p) => p.name): StripPiece[] {
  const b = dayBounds(day);
  if (!b) return [];
  const [from, to] = b;
  const len = to - from;
  return pieces
    .map((p, i) => {
      const s = Math.max(from, p.startMs);
      const e = Math.min(to, p.endMs);
      if (e <= s) return null;
      return {
        key: `${p.startMs}-${i}`,
        left: ((s - from) / len) * 100,
        width: Math.max(0.2, ((e - s) / len) * 100),
        kind: p.kind,
        tip: `${label(p)} · ${categoryName(p.category)} · ${formatTime(new Date(p.startMs))} to ${formatTime(new Date(p.endMs))}`,
      };
    })
    .filter((p): p is StripPiece => p !== null);
}

/** Where the hour marks go on the strip, in percent (24 of them, 23 or 25 on a DST day). */
export function hourMarks(day: string): { hour: number; left: number }[] {
  const b = dayBounds(day);
  if (!b) return [];
  const [from, to] = b;
  const out: { hour: number; left: number }[] = [];
  for (let t = from; t < to; t += 3_600_000) out.push({ hour: new Date(t).getHours(), left: ((t - from) / (to - from)) * 100 });
  return out;
}
