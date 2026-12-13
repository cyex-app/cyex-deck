// V115-ST10 The parts bar of a stream (what was watched live and as a VOD) and the resume button.

import type { WatchKind, WatchPart, WatchResume } from '../../ipc/stats.ts';
import { clock } from './format.ts';
import { S } from './strings.ts';

export interface Span {
  from: number;
  to: number;
}

/** Sorted, overlapping or touching spans (gap ≤ `tol` s) joined. */
export function union(spans: readonly Span[], tol = 1): Span[] {
  const sorted = spans
    .filter((s) => Number.isFinite(s.from) && Number.isFinite(s.to) && s.to > s.from)
    .map((s) => ({ from: s.from, to: s.to }))
    .sort((a, b) => a.from - b.from);
  const out: Span[] = [];
  for (const s of sorted) {
    const last = out[out.length - 1];
    if (last && s.from <= last.to + tol) last.to = Math.max(last.to, s.to);
    else out.push(s);
  }
  return out;
}

export interface Segment {
  kind: 'live' | 'vod';
  /** Percent of the bar. */
  left: number;
  width: number;
  tip: string;
}

/** The bar's end: the longest of the known length and the furthest watched second. */
export function barEnd(lengthS: number, parts: readonly WatchPart[]): number {
  return Math.max(lengthS > 0 ? lengthS : 0, ...parts.map((p) => p.toS), 0);
}

const NAMES: Record<'live' | 'vod', string> = { live: 'Live', vod: 'VOD' };

/** VOD parts first, live on top; at least 0,4 % wide so a short look still shows. */
export function segments(lengthS: number, parts: readonly WatchPart[]): Segment[] {
  const end = barEnd(lengthS, parts);
  if (end <= 0) return [];
  const of = (kind: WatchKind) => union(parts.filter((p) => p.kind === kind).map((p) => ({ from: Math.max(0, p.fromS), to: p.toS })));
  return (['vod', 'live'] as const).flatMap((kind) =>
    of(kind).map((s) => ({
      kind,
      left: (s.from / end) * 100,
      width: Math.max(0.4, ((s.to - s.from) / end) * 100),
      tip: `${NAMES[kind]} ${clock(s.from)} to ${clock(s.to)}`,
    })),
  );
}

/** Where the resume tick sits, in percent, or null. */
export function tickAt(lengthS: number, parts: readonly WatchPart[], resume: WatchResume | null): number | null {
  const end = barEnd(lengthS, parts);
  if (!resume || end <= 0) return null;
  return Math.min(100, Math.max(0, (resume.atS / end) * 100));
}

export const BACK_S = 5;
export const END_S = 30;

export type ResumeAction =
  | { kind: 'continue'; vodId: string; at: number; label: string; tip: string }
  | { kind: 'again'; vodId: string; at: 0; label: string; note: string }
  | { kind: 'find'; label: string; tip: string };

/** "Continue in VOD" 5 s before the spot; "Watch again" from 0 in the last 30 s; "Find the VOD" while its id is unknown. */
export function resumeAction(resume: WatchResume | null, lengthS: number): ResumeAction | null {
  if (!resume) return null;
  if (!resume.vodId) return { kind: 'find', label: S.findVod, tip: S.vodUnknown };
  const atEnd = resume.atEnd || (lengthS > 0 && resume.atS >= lengthS - END_S);
  if (atEnd) return { kind: 'again', vodId: resume.vodId, at: 0, label: S.watchAgain, note: S.watchedEnd };
  const at = Math.max(0, Math.floor(resume.atS - BACK_S));
  return { kind: 'continue', vodId: resume.vodId, at, label: S.continueVod, tip: S.opensAt(clock(at)) };
}
