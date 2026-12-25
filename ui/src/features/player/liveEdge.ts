// V1061-01..03 Live edge math: how far behind, where a rewind may land, what play does after a pause.

import type { HlsConfig } from 'hls.js';

import { ll7Old, StreamLoader } from './fmp4Stream.ts';
import { ProgressiveLoader } from './progressive.ts';
import { clock } from './time.ts';
import { tune } from './tuning.ts';

export const ENTER_BEHIND = 4; // s behind before the button says so
export const EXIT_BEHIND = 2; // s behind under which it's live again (no flicker)
export const PAUSE_STOP_MS = 10 * 60_000; // Q16 a
export const DVR_GAP = 20; // Twitch's `savvy-gap-seconds` default
export const DVR_YOUNG = 120; // s: ask Twitch again while the stream is this young
export const DVR_RETRY_MS = 15_000;
export const COALESCE_MS = 500; // Twitch's queueDVRSeek: presses add up, sent once

/** Seconds behind the live point, null when unknown. Never negative. */
export function behindLive(sync: number | null, current: number): number | null {
  if (sync === null || !Number.isFinite(sync) || !Number.isFinite(current)) return null;
  return Math.max(0, sync - current);
}

/** Hysteresis: 'live' until behind > ENTER_BEHIND, 'behind' until behind < EXIT_BEHIND. null keeps prev. */
export function liveState(prev: 'live' | 'behind', behind: number | null): 'live' | 'behind' {
  if (behind === null) return prev;
  if (prev === 'live') return behind > ENTER_BEHIND ? 'behind' : 'live';
  return behind < EXIT_BEHIND ? 'live' : 'behind';
}

/** Whole seconds since `startedAt` (RFC 3339), ≥ 0; null or a bad date → 0. */
export function uptimeAt(startedAt: string | null, now: number): number {
  if (!startedAt) return 0;
  const t = Date.parse(startedAt);
  if (Number.isNaN(t)) return 0;
  return Math.max(0, Math.floor((now - t) / 1000));
}

/** V109-F72 Whether two stream start texts are the same instant; texts that don't parse
 *  compare as text. */
export function sameStart(a: string, b: string): boolean {
  const x = Date.parse(a);
  const y = Date.parse(b);
  return Number.isNaN(x) || Number.isNaN(y) ? a === b : x === y;
}

/** V109-F72 Seconds since `startedAt` to the ms, for the bar: `uptimeAt` is whole seconds and
 *  ticks once a second, so the bar's end stepped a second at a time under a smooth play head. */
export function edgeAt(startedAt: string | null, now: number): number {
  if (!startedAt) return 0;
  const t = Date.parse(startedAt);
  if (Number.isNaN(t)) return 0;
  return Math.max(0, (now - t) / 1000);
}

/** Bar seek: within DVR_GAP of uptime → 'live', else clamped to [min, uptime − DVR_GAP].
 *  `min`: where going back can start (0 for Twitch's rewind, the replay's start, V108-N24). */
export function dvrTarget(t: number, uptime: number, min = 0): number | 'live' {
  if (uptime - t < DVR_GAP) return 'live';
  return Math.max(min, t);
}

/** V110-U62 A bar seek that asks for a second before where going back can start (a second of slack
 *  for the bar's rounding). */
export function beforeStart(t: number, min: number): boolean {
  return min > 0 && t < min - 1;
}

/** Key step from `base`. Back into the gap lands at uptime − DVR_GAP (A-L5); forward into it → 'live'. */
export function stepTarget(base: number, s: number, uptime: number, min = 0): { at: number | 'live'; edge: 'start' | null } {
  const t = base + s;
  if (s > 0 && uptime - t < DVR_GAP) return { at: 'live', edge: null };
  const max = uptime - DVR_GAP;
  if (max <= min) return { at: 'live', edge: 'start' };
  return { at: Math.min(max, Math.max(min, t)), edge: t < min ? 'start' : null };
}

/** V108-N24 Replay lengths offered in settings, minutes; 0 is off. */
export const REPLAY_MINUTES = [0, 2, 5, 10, 15, 30] as const;

/** V108-N24 The offered length closest to `n` (a hand-edited setting still shows). */
export function replayChoice(n: number): number {
  return REPLAY_MINUTES.reduce((best, m) => (Math.abs(m - n) < Math.abs(best - n) ? m : best), 5);
}

/** V108-LL4 s a slightly fast local clock may put a frame "in the future" and still count as 0. */
export const CLOCK_SLACK = 0.5;

/** V108-LL4 Latency as twitch.tv's stats show it: now minus the playing frame's program date time
 *  (EXT-X-PROGRAM-DATE-TIME), in s. hls.latency is the distance to the playlist's end, which lists
 *  Twitch's prefetch segments (not made yet) and so reads seconds too high. null without a date,
 *  or when the clocks disagree by more than CLOCK_SLACK. */
export function broadcastLatency(nowMs: number, playingDateMs: number | null | undefined): number | null {
  if (playingDateMs == null || !Number.isFinite(playingDateMs) || !Number.isFinite(nowMs)) return null;
  const s = (nowMs - playingDateMs) / 1000;
  if (s < -CLOCK_SLACK) return null;
  return Math.max(0, s);
}

/** A max latency hls.js never reaches: it doesn't pull the player to the edge. */
export const NO_EDGE_PULL = 1e9;

/** d-1 hls.js's max latency. Paused, it never pulls the video to the edge: it seeked the
 *  paused video forward every 6-8 s, so the button read -0:06, -0:02... instead of counting up. */
export function maxLatency(lowLatency: boolean, paused: boolean, hold = 0): number {
  if (paused) return NO_EDGE_PULL;
  return lowLatency ? 12 + hold : 20;
}

/** d-1 Paused at live: how far behind, counting up from the pause, one second a second. */
export function pausedBehind(atPause: number | null, pausedMs: number): number | null {
  return atPause === null ? null : atPause + Math.max(0, pausedMs) / 1000;
}

/** s from the listed end hls.js syncs to. V118-103 `hold`: further back (reserve.ts). */
export const syncDistance = (lowLatency: boolean, hold = 0): number => (lowLatency ? tune().syncLow + hold : 8);

/** The live part of the hls.js config (today's values). */
export function liveConfig(lowLatency: boolean, patience?: Patience, hold = 0): Partial<HlsConfig> {
  const c: Partial<HlsConfig> = {
    // Segments still being made sit at the end: start two from the end.
    // V108-LL5 hls.js never syncs closer than one EXT-X-TARGETDURATION from the listed end; with
    // low latency the stitched playlist lists 3 (stitch.rs), so 5 lands 5 to 3 s from it. 4 and
    // 4,5 landed inside the held part of an fMP4 segment and stalled after a Live press.
    liveSyncDuration: syncDistance(lowLatency, hold),
    liveMaxLatencyDuration: maxLatency(lowLatency, false, hold),
    backBufferLength: 10,
    maxBufferLength: 12,
    maxMaxBufferLength: 20,
    fragLoadPolicy: liveFragPolicy(lowLatency, patience),
  };
  // V108-LL3 Low latency plays the segment still being made as it arrives (progressive.ts):
  // Twitch's newest frames show about a second sooner. Rewind, replay and VODs load whole.
  // V108-LL7 fMP4 streams whole too, in 32 KB pieces (fmp4Stream.ts).
  return lowLatency ? { ...c, progressive: true, fLoader: ll7Old() ? ProgressiveLoader : StreamLoader } : c;
}

/** V116-41 How long a live segment may send nothing before it's asked again: every stall over
 *  1 s in the 2026/12/19 runs was one segment hanging 2,8-7 s, and when hls.js asked again
 *  (after its 10 s) the new request answered in 1 s. A first byte normally comes in 0,1 s
 *  (prefetch at most 1,6 s seen). Asked again at once, up to 3 times: the last try ends where
 *  hls.js's first one used to (10 s low latency, 16 s normal). */
export const LIVE_FIRST_BYTE_MS = { low: 2500, normal: 4000 } as const;
export const LIVE_TIMEOUT_TRIES = 3;

/** V118-62 The longest wait for a first byte: hls.js's own, and ours before V116-41. */
export const FIRST_BYTE_MAX_MS = 10_000;

/** V118-62 How long the next segment may send nothing. Asking again starts the wait over: on a line
 *  (or a PC) where every answer takes 3 s, no segment ever came within 2,5 s; hls.js then jumped to
 *  the edge, went through the qualities and stood for 20 s and more. So each try that got nothing
 *  doubles the time for the next, and an answer well within the first limit sets it back: one hung
 *  request is still asked again after 2,5 s. */
export class Patience {
  private late = 0;
  private readonly first: number;

  constructor(first: number) {
    this.first = first;
  }

  get ms(): number {
    return Math.min(FIRST_BYTE_MAX_MS, this.first * 2 ** this.late);
  }

  /** A segment sent nothing in time. */
  timedOut(): void {
    this.late = Math.min(this.late + 1, 4);
  }

  /** A segment came, its first byte after `ms`. */
  came(ms: number): void {
    if (ms <= this.first * 0.8) this.late = 0;
  }
}

export function liveFragPolicy(
  lowLatency: boolean,
  patience = new Patience(lowLatency ? LIVE_FIRST_BYTE_MS.low : LIVE_FIRST_BYTE_MS.normal),
): HlsConfig['fragLoadPolicy'] {
  return {
    default: {
      // Read by hls.js at every load.
      get maxTimeToFirstByteMs() {
        return patience.ms;
      },
      // A 2 s segment that trickles in for 20 s is as good as gone.
      maxLoadTimeMs: 20_000,
      timeoutRetry: { maxNumRetry: LIVE_TIMEOUT_TRIES, retryDelayMs: 0, maxRetryDelayMs: 0 },
      // hls.js's own for errors (not timeouts).
      errorRetry: { maxNumRetry: 6, retryDelayMs: 1000, maxRetryDelayMs: 8000 },
    },
  };
}

/** The rewind VOD's config: an EVENT playlist hls.js would treat as live. A huge max
 *  latency keeps hls.js from pulling the player to the VOD's edge. */
export function dvrConfig(startAt: number): Partial<HlsConfig> {
  return {
    backBufferLength: 20,
    maxBufferLength: 30,
    maxMaxBufferLength: 40,
    startPosition: startAt,
    liveSyncDuration: 4,
    liveMaxLatencyDuration: NO_EDGE_PULL,
  };
}

/** Q15 a, Q16 a What play does after a pause. A pause at live comes back fully live, however
 *  short (user, 2026/10/31: no play-on under 1 s, no play-on from the N24 replay); only a
 *  deliberate rewind stays. */
export function resumePlan(o: { pausedMs: number; inVod: boolean; stopped: boolean }): 'sync' | 'reopen' | 'stay' | 'reload' {
  if (o.inVod) return o.stopped ? 'reload' : 'stay';
  if (o.stopped || o.pausedMs >= PAUSE_STOP_MS) return 'reopen';
  return 'sync';
}

/** s behind the live point a jump to live leaves as is (a seek that small only stutters). */
export const LIVE_SNAP = 0.3;

/** Whether going live has to move the play head to `sync` (2026/10/31: it used to leave up to 1 s). */
export function needsLiveSeek(sync: number, current: number): boolean {
  return sync - current >= LIVE_SNAP;
}

/** Q23 "Chat is live. The stream is 2:14 behind." */
export function chatBarText(behind: number): string {
  return `Chat is live. The stream is ${clock(behind)} behind.`;
}

/** V1061-01 U10 End of the buffered range that holds `t`, null when none does. */
export function rangeEnd(r: { length: number; start(i: number): number; end(i: number): number }, t: number, slack = tune().rangeTolerance): number | null {
  let end: number | null = null;
  for (let i = 0; i < r.length; i++) if (r.start(i) - slack <= t && t <= r.end(i)) end = r.end(i);
  return end;
}

/** V111-32 s a Live press must gain before it moves the play head forward inside the buffer
 *  (smaller only stutters), and how long after the press it keeps looking. */
export const EDGE_MIN = 0.5;
export const EDGE_WINDOW_MS = 7000;
/** V111-32 s of buffer readings a move needs: two segments' swing, as steering reads it (steer.ts). */
export const EDGE_SPAN = 3.5;
/** V111-32 Moves one press may make inside the buffer. */
export const EDGE_SNAPS = 2;

export interface Ahead {
  /** s */
  at: number;
  /** s buffered past the play head */
  ahead: number;
}

/** V111-32 Low latency: how far a Live press can move the play head forward inside the buffer.
 *  hls.js's `liveSyncPosition` sits one target duration from the listed end, so a press landed 3 to
 *  5 s behind and steering crept the rest at 1,05× (40 s for 2 s). The least buffer over the
 *  readings is what is surely spare (segments land whole, the buffer swings by one); keeping
 *  `spare` of it, the rest can go. null when the readings span under EDGE_SPAN or it gains under
 *  EDGE_MIN. */
export function edgeJump(aheads: readonly Ahead[], spare: number): number | null {
  if (aheads.length < 2) return null;
  const span = aheads[aheads.length - 1].at - aheads[0].at;
  if (!(span >= EDGE_SPAN)) return null;
  let least = Infinity;
  for (const a of aheads) least = Math.min(least, a.ahead);
  const d = least - Math.max(0, spare);
  return Number.isFinite(d) && d >= EDGE_MIN ? d : null;
}

/** V111-32 Adds a reading, keeps the last `keep` s. A jump of `moved` s inside the buffer takes
 *  as much off every earlier reading. */
export function addAhead(aheads: Ahead[], at: number, ahead: number, keep = EDGE_SPAN + 0.5): Ahead[] {
  const out = aheads.filter((a) => a.at >= at - keep);
  out.push({ at, ahead });
  return out;
}

export function shiftAheads(aheads: readonly Ahead[], moved: number): Ahead[] {
  return aheads.map((a) => ({ at: a.at, ahead: a.ahead - moved }));
}

/** V111-32 s a Live press would gain now: behind hls.js's live point, or (low latency, `jump`)
 *  spare buffer beyond what steering keeps. */
export function liveGain(behind: number | null, jump: number | null): number {
  return Math.max(behind ?? 0, jump ?? 0);
}

/** V111-32 s of gain from which the Live button works while it reads "Live" (drifted behind:
 *  the hysteresis keeps "Live" up to ENTER_BEHIND). */
export const DRIFT_GAIN = 1;

/** V111-32 Whether a Live button click does anything. */
export function canGoLive(atLive: boolean, gain: number): boolean {
  return !atLive || gain >= DRIFT_GAIN;
}
