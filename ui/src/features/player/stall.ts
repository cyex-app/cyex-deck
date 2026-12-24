// d-4 A live stream that stops moving while it should play: after STALL_MS it says so and
// reopens, again STALL_MS after each try, until the picture moves.

import { MASTER_WAIT_MS } from './recheck.ts';
import { FRAMES_MOVED, MOVED_S } from './stallWatch.ts';

export const STALL_MS = 10_000;
/** V116-17 (c) A start, reopen or media recovery that has buffered nothing yet is the loader's to
 *  judge (its own timeouts: the master, then a playlist and a segment), not the 10 s stall clock,
 *  which starts once media is in. A start that hangs without an error is tried again after this.
 *  V116-19 Past the master's wait and a little more: a reopen before it asked a master that was
 *  still on its way again. V116-21 30 + 15 = 45 s. */
export const START_MS = MASTER_WAIT_MS + 15_000;
/** V110-F62 A frozen picture says "Buffering…" after this, before the stall note at STALL_MS. */
export const BUFFER_NOTE_MS = 5000;
export const BUFFER_TEXT = 'Buffering…';
export const STALL_TEXT = 'Stream stalled. Trying again…';
/** L19 The player can't start: no MediaSource, or no decoder for any quality (Linux). */
export const CODECS_TEXT = 'Video needs GStreamer codecs.';
/** rd-3 Once stalled, it takes this many checks (seconds) of steady play to clear: a reopen's
 *  new source plays a moment and stalls again, and the note flickered with each try. */
export const CLEAR_CHECKS = 3;

/** qd-3 Once stalled, new content clears it after this many checks: it plays past anything shown
 *  before, so it can't be a reopen replaying the last segments. */
export const CLEAR_NEW_CHECKS = 2;
/** qd-3 How far past the newest shown content (program date time) counts as new, in ms. */
export const NEW_MS = 1000;
/** qd-3 A playlist that ends this close to the stuck picture: the stream stopped, not the loading. */
export const EDGE_NEAR_MS = 3000;
/** V118-73 How far (ms) past the playlist's newest listed content a picture can be: the segments
 *  still being made aren't listed. */
export const PAST_EDGE_MS = 10_000;

export interface StallState {
  /** Play head at the last check. */
  readonly pos: number;
  /** When it last moved (or stopped being watched). */
  readonly at: number;
  /** The last reopen. */
  readonly tried: number;
  readonly stalled: boolean;
  /** rd-3 Checks in a row with steady play since the stall. */
  readonly moving: number;
  /** qd-3 Newest content shown (program date time, ms), null when the stream has none. */
  readonly seen: number | null;
  /** qd-3 `seen` when the stall began: only content past it is progress. */
  readonly frontier: number | null;
  /** qd-3 The playlist's newest content at the last try. */
  readonly edgeAt: number | null;
  /** V116-17 (c) When the current load began waiting for its first media; null when not loading. */
  readonly loadSince: number | null;
}

/** none: nothing to do. retry: show the note (if not yet) and reopen. clear: it moves again. */
export type StallAction = 'none' | 'retry' | 'clear';

export const stallStart = (now: number, pos = 0, seen: number | null = null): StallState => ({
  pos,
  at: now,
  tried: 0,
  stalled: false,
  moving: 0,
  seen,
  frontier: null,
  edgeAt: null,
  loadSince: null,
});

const later = (a: number | null, b: number | null | undefined): number | null => (b == null ? a : a === null ? b : Math.max(a, b));

/** One check, once a second. `active`: it should be playing (not paused by the user, held,
 *  failed or in an ad break). `ready`: the element plays with data (not paused, not seeking,
 *  enough buffered): only then a moved play head is progress. A reopen's new source or seek
 *  moves it without playing, and a jump of more than a few seconds is no play either.
 *  qd-3 `date`: the program date time at the play head; `edge`: the playlist's newest. Once
 *  stalled, only content newer than any shown before is progress (a reopen of a stuck stream
 *  replays its last segments), and a playlist that grew since the last try retries at once. */
export function stallStep(
  s: StallState,
  o: {
    now: number;
    pos: number;
    active: boolean;
    ready: boolean;
    date?: number | null;
    edge?: number | null;
    /** V116-17 (a, b) Genuine clock advance since the last check (s, stallWatch.ts): seeks and
     *  nudges left out, readyState not asked. When given it decides play, not `pos`/`ready`. */
    clock?: number;
    /** V116-17 Frames presented since the last check, null when not counted. */
    frames?: number | null;
    /** V116-17 (c) The current load (start, reopen, media recovery) has buffered nothing yet. */
    loading?: boolean;
  },
): { s: StallState; action: StallAction } {
  const d = o.pos - s.pos;
  const watched = o.clock !== undefined;
  const played = watched ? o.clock! > MOVED_S || (o.frames ?? 0) >= FRAMES_MOVED : o.ready && d > 0.05;
  // V118-73 Where a stream's timestamps start over, hls.js can date the picture minutes ahead for a
  // moment. Taken as shown, everything after it counted as old: the stream was reopened every 2 s
  // until the clock had caught up. Nothing is newer than its playlist.
  const top = o.edge == null ? Infinity : o.edge + PAST_EDGE_MS;
  const real = (v: number | null): number | null => (v !== null && v > top ? o.edge! : v);
  const at = o.ready || (watched && played) ? (o.date ?? null) : null;
  const date = at !== null && at > top ? null : at;
  const seen = later(real(s.seen), date);
  if (s.frontier !== real(s.frontier)) s = { ...s, frontier: real(s.frontier) };
  if (!o.active) return { s: stallStart(o.now, o.pos, seen), action: s.stalled ? 'clear' : 'none' };
  if (o.loading && !played) return loading(s, o, seen);
  if (!s.stalled) {
    if (played) return { s: stallStart(o.now, o.pos, seen), action: 'none' };
    const next = { ...s, pos: o.pos, seen, loadSince: null };
    if (o.now - s.at < STALL_MS) return { s: next, action: 'none' };
    return { s: { ...next, stalled: true, tried: o.now, moving: 0, frontier: s.seen, edgeAt: o.edge ?? null }, action: 'retry' };
  }
  const byDate = s.frontier !== null && date !== null;
  // qd-3 New content counts from its first check, even after a jump: hls.js skips to the
  // edge when the playlist goes on, and a reopen's new source lands there too.
  const step = watched ? played : d > 0.05;
  const moved = byDate ? date > s.frontier! + NEW_MS && step : watched ? played : o.ready && d > 0.05 && d < 3;
  const moving = moved ? s.moving + 1 : 0;
  if (moving >= (byDate ? CLEAR_NEW_CHECKS : CLEAR_CHECKS)) return { s: stallStart(o.now, o.pos, seen), action: 'clear' };
  const next = { ...s, pos: o.pos, moving, seen, loadSince: null };
  if (moving > 0) return { s: next, action: 'none' };
  // qd-3 The stream itself had stopped (its playlist ended at the stuck picture) and goes on
  // again: try now, not at the next 10 s. A playlist that grows while nothing loads waits.
  const stopped = s.edgeAt !== null && s.frontier !== null && s.edgeAt <= s.frontier + EDGE_NEAR_MS;
  const grew = stopped && o.edge != null && o.edge > s.edgeAt! + NEW_MS && o.now - s.tried >= 2000;
  // rd-3 STALL_MS after the last try; not while it plays on.
  if (o.now - s.tried < STALL_MS && !grew) return { s: next, action: 'none' };
  return { s: { ...next, tried: o.now, moving: 0, edgeAt: o.edge ?? s.edgeAt }, action: 'retry' };
}

/** V116-17 (c, e) Nothing buffered yet on this load: the stall clock holds (it starts when
 *  media is in), so a slow master or a media recovery isn't torn down by a reopen. Only a load
 *  that waits START_MS without an error of its own is tried again. */
function loading(s: StallState, o: { now: number; pos: number; edge?: number | null }, seen: number | null): { s: StallState; action: StallAction } {
  const since = s.loadSince ?? (s.stalled ? s.tried : s.at);
  const base = { ...s, pos: o.pos, seen, moving: 0 };
  if (o.now - since < START_MS) {
    // Stalled, the next try counts from when this load has media; otherwise the freeze does.
    return { s: s.stalled ? { ...base, tried: o.now, loadSince: since } : { ...base, at: o.now, loadSince: since }, action: 'none' };
  }
  const frontier = s.stalled ? s.frontier : s.seen;
  return { s: { ...base, stalled: true, tried: o.now, at: o.now, frontier, edgeAt: o.edge ?? s.edgeAt, loadSince: null }, action: 'retry' };
}
