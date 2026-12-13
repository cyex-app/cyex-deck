// V115-ST3 What a counted piece becomes on its way to Rust, and how a window's pieces fit in
// its calls. Pure: no DOM, no IPC.

import type { WatchReport } from '../../ipc/stats.ts';
import type { Piece } from './counter.ts';

/** The most one call carries (Rust's MAX_REPORTS). */
export const MAX_REPORTS = 64;
/** Rust counts at most this much of one piece (MAX_PIECE_MS): merged pieces stay under it. */
export const MAX_PIECE_MS = 180_000;
/** Pieces this close in wall and media time are one. */
const TOUCH_MS = 1_000;

/** A player's details, as every piece of it carries them. */
export type Ctx = Omit<WatchReport, 'startMs' | 'endMs' | 'fromS' | 'toS' | 'uptimeS' | 'clip'> & {
  clip: { slug: string; title: string; lengthS: number } | null;
};

/** No media position (a live stream without its start): no span, so Rust keeps no parts. */
export function toReport(p: Piece<Ctx>): WatchReport {
  const c = p.ctx;
  const start = c.startedAt ? Date.parse(c.startedAt) : NaN;
  const fromS = p.from;
  const toS = fromS === null ? null : (p.to ?? fromS + (p.endMs - p.startMs) / 1000);
  return {
    ...c,
    clip: c.clip ? { ...c.clip, play: p.play } : null,
    startMs: Math.round(p.startMs),
    endMs: Math.round(p.endMs),
    fromS,
    toS,
    uptimeS: c.kind === 'live' && Number.isFinite(start) ? Math.max(0, (p.endMs - start) / 1000) : null,
  };
}

/** The same player, stream and category. */
function same(a: WatchReport, b: WatchReport): boolean {
  return (
    a.kind === b.kind &&
    (a.channel.id ?? '') === (b.channel.id ?? '') &&
    a.channel.login.toLowerCase() === b.channel.login.toLowerCase() &&
    a.category === b.category &&
    a.startedAt === b.startedAt &&
    a.vodId === b.vodId &&
    a.clip?.slug === b.clip?.slug
  );
}

/** `b` goes on where `a` stopped, in wall and media time, and the two fit in one piece. */
function touches(a: WatchReport, b: WatchReport): boolean {
  if (b.startMs < a.endMs - TOUCH_MS || b.startMs - a.endMs > TOUCH_MS) return false;
  if (b.endMs - a.startMs > MAX_PIECE_MS) return false;
  if (a.toS === null || b.fromS === null) return a.toS === null && b.fromS === null && a.fromS === null && b.toS === null;
  return Math.abs(b.fromS - a.toS) <= TOUCH_MS / 1000;
}

/** Adjacent pieces of the same player and stream merged into one (several speeds in a minute
 *  come out as several pieces). */
export function merge(batch: readonly WatchReport[]): WatchReport[] {
  const out: WatchReport[] = [];
  for (const r of batch) {
    let at = -1;
    for (let i = out.length - 1; i >= 0; i--) {
      if (same(out[i], r)) {
        at = i;
        break;
      }
    }
    const prev = at >= 0 ? out[at] : null;
    if (prev && touches(prev, r)) {
      out[at] = {
        ...r,
        startMs: prev.startMs,
        fromS: prev.fromS,
        clip: r.clip ? { ...r.clip, play: r.clip.play || !!prev.clip?.play } : null,
      };
    } else {
      out.push({ ...r });
    }
  }
  return out;
}

/** What a window has, in calls Rust takes whole: merged first when there is more than one call
 *  holds, then split. Nothing is dropped. */
export function fit(batch: readonly WatchReport[], max: number = MAX_REPORTS): WatchReport[][] {
  const all = batch.length > max ? merge(batch) : [...batch];
  const calls: WatchReport[][] = [];
  for (let i = 0; i < all.length; i += max) calls.push(all.slice(i, i + max));
  return calls;
}
