// V118-103 How much further from the listed end a low latency stream plays than the usual few
// seconds. Two reasons (Mint tester, 2026/12/25; the same on Windows):
// 1. Twitch lists the next two pieces before they're made (stitch.rs `push_prefetch`). With 2 s
//    pieces the listed end is about 4 s ahead of what exists, with a 4,17 s keyframe interval (250
//    frames at 60) over 8 s. Distances that count from it left such a stream no buffer, and
//    after a stop hls.js found it "too far back" and jumped into a piece still being made.
// 2. A broadcast that hiccups sends nothing for 2 to 5 s. The stop itself puts the player that much
//    further back; the speed-up (Windows) or that jump then ate it, and the next hiccup stopped it
//    again. Part of a long stop is kept from then on, and given back while the stream runs well.
// A stream with 2 s pieces that never stops for long plays as close to live as before.

/** Pieces listed ahead of time. */
const LISTED_AHEAD = 2;
/** s a piece usually lasts, with some slack; the constants in liveEdge.ts are for these. */
const USUAL_PIECE = 2.1;
/** s: a longer piece is a one-off (a cut, a frozen encoder), not what the stream does. */
const LONGEST_PIECE = 6;
/** ms a stop has to last to count; shorter ones are steer.ts's (a step of 0,3 s each). */
export const LONG_STOP_MS = 2000;
/** Of a long stop, how much is kept, and the most of all of them, s. */
const KEEP_SHARE = 0.7;
export const RESERVE_MAX = 4;
/** After this long without a long stop 1 s is given back, and again after as long. */
export const GIVE_BACK_MS = 300_000;

export class Reserve {
  private ahead = 0;
  private kept = 0;
  private since = 0;

  /** The newest pieces of the list, their lengths in s. True when the distance changed. */
  pieces(lengths: readonly number[]): boolean {
    // The middle one: a single short or long piece (a cut) changes nothing.
    const usual = lengths.length ? Math.min(LONGEST_PIECE, [...lengths].sort((a, b) => a - b)[Math.floor(lengths.length / 2)]) : 0;
    const next = usual > USUAL_PIECE ? LISTED_AHEAD * (usual - 2) : 0;
    const changed = Math.abs(next - this.ahead) > 0.25;
    if (changed) this.ahead = next;
    return changed;
  }

  /** A stop of `ms` ended at `now` (ms). */
  stopped(ms: number, now: number): void {
    if (ms < LONG_STOP_MS) return;
    this.kept = Math.min(RESERVE_MAX, this.spare(now) + (ms / 1000) * KEEP_SHARE);
    this.since = now;
  }

  /** s of buffer to keep above the usual. */
  spare(now: number): number {
    return Math.max(0, this.kept - Math.floor((now - this.since) / GIVE_BACK_MS));
  }

  /** s to add to every distance from the listed end. */
  hold(now: number): number {
    return this.ahead + this.spare(now);
  }
}
