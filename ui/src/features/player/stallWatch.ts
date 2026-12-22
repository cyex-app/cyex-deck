// V116-17 What the media clock and the picture really did between two stall checks (stall.ts).
// The check used to compare the play head once a second and count it only when the element
// said it was ready (readyState >= 3) at that very moment: a player that played 0.9 s of every
// second, unready for the last 0.1 s, read as stalled when the check fell in that slice. And a
// seek counted as play: hls.js nudges a stuck play head 0.1 s at a time, which kept a frozen
// picture from ever reading as stalled. Now the media events feed this watch as they come
// (`timeupdate`, `seeking`, `seeked`); only forward steps the wall clock allows count, seeks of
// anyone (ours, hls.js's nudges and hole skips) never do. The once-a-second check takes the sums.

/** How much faster than the wall clock the play head may move and still be play: steering's
 *  fastest rate with room for late events. */
const RATE_ROOM = 1.5;
/** s a step may exceed that (event timing). */
const STEP_ROOM = 0.25;

/** One check's worth: genuine clock advance (s), presented frames (null: not counted now),
 *  seeks seen. */
export interface Took {
  clock: number;
  frames: number | null;
  jumps: number;
}

/** What it saw since the player was made, for diagnostics (never shown to users). */
export interface WatchCounts {
  /** Checks where the clock moved and no frame was presented (picture frozen, sound on). */
  clockOnly: number;
  /** Checks where frames were presented and the clock didn't move. */
  framesOnly: number;
  /** Seeks (ours and hls.js's). */
  jumps: number;
  /** hls.js nudges and hole skips (BUFFER_NUDGE_ON_STALL, BUFFER_SEEK_OVER_HOLE). */
  nudges: number;
  /** hls.js BUFFER_STALLED_ERROR reports. */
  stalls: number;
}

export class StallWatch {
  private pos = 0;
  private at = 0;
  /** A seek is on: changes until `seeked` are jumps. */
  private jumping = false;
  private clock = 0;
  private jumpsNow = 0;
  /** Frames presented since the last take, counted by the caller. */
  frames = 0;
  readonly counts: WatchCounts = { clockOnly: 0, framesOnly: 0, jumps: 0, nudges: 0, stalls: 0 };

  /** A new source or a fresh start: the next change is no play. */
  rebase(pos: number, now: number): void {
    this.pos = pos;
    this.at = now;
  }

  /** `timeupdate`, or the check reading the element itself. `rate`: playbackRate. */
  time(pos: number, now: number, seeking: boolean, rate = 1): void {
    const d = pos - this.pos;
    if (d !== 0 && !seeking && !this.jumping && d > 0 && d <= ((now - this.at) / 1000) * Math.max(rate, 1) * RATE_ROOM + STEP_ROOM) {
      this.clock += d;
    } else if (d !== 0 && !seeking && !this.jumping) {
      // Backwards (a new source starts at 0) or further than play could go: a jump nobody announced.
      this.jumpsNow++;
    }
    this.pos = pos;
    this.at = now;
  }

  /** `seeking`: whatever moves the play head now is a jump. */
  seeking(): void {
    this.jumping = true;
    this.jumpsNow++;
  }

  /** `seeked`: play counts again from here. */
  seeked(pos: number, now: number): void {
    this.jumping = false;
    this.rebase(pos, now);
  }

  /** hls.js moved the play head itself (it set currentTime before telling): from here. */
  nudged(pos: number, now: number): void {
    this.counts.nudges++;
    this.rebase(pos, now);
  }

  /** The sums since the last take; `framesOn`: the frame count ran the whole time. */
  take(framesOn: boolean): Took {
    const out: Took = { clock: this.clock, frames: framesOn ? this.frames : null, jumps: this.jumpsNow };
    if (out.frames !== null) {
      if (out.clock > MOVED_S && out.frames === 0) this.counts.clockOnly++;
      else if (out.frames >= FRAMES_MOVED && out.clock <= MOVED_S) this.counts.framesOnly++;
    }
    this.counts.jumps += out.jumps;
    this.clock = 0;
    this.jumpsNow = 0;
    this.frames = 0;
    return out;
  }
}

/** s of clock advance in a check that counts as play (the old play head threshold). */
export const MOVED_S = 0.05;
/** Frames presented in a check that count as a moving picture: one is just a seek's frame. */
export const FRAMES_MOVED = 3;

/** V116-17 (d) Why `play()` was refused. AbortError is a source or seek replacing the play
 *  (expected, quiet); anything else (NotAllowedError, NotSupportedError…) is kept and logged. */
export function playRefusal(e: unknown): { name: string; quiet: boolean } {
  const name = (e as { name?: unknown } | null)?.name;
  const n = typeof name === 'string' && name ? name : 'Error';
  return { name: n, quiet: n === 'AbortError' };
}

/** L164 Frames shown so far (decoded minus dropped), or null where the count isn't one. WebKitGTK's
 *  `totalVideoFrames` isn't cumulative (21 after 898 s of play, WSL 24.04, 2026/12/17), so a count
 *  that falls back and climbs again would read as frames shown while the clock stands: on Linux the
 *  stall check goes by the media clock only. */
export function shownOf(q: { totalVideoFrames: number; droppedVideoFrames: number } | null, os: string): number | null {
  if (!q || os === 'linux') return null;
  return q.totalVideoFrames - q.droppedVideoFrames;
}
