// Captions pass 4: which seeks start a new playback generation, and frame stamps in media time.
//
// Low-latency live play jumps the play head forward by a fraction of a second to catch up with
// the live edge (player/engine.svelte.ts `edgeStep`). The audio just goes on, so the recogniser
// keeps its sentence: same generation, and the media time base follows by itself (every frame
// is stamped from `currentTime`). A real discontinuity (backward, far forward, new source,
// new audio track) resets.

/** Largest forward jump past where play would be that still counts as a catch-up, s. */
export const CATCH_UP_MAX = 3;
/** Backward wobble that isn't a seek back (timer jitter), s. */
const JITTER = 0.25;

/** The play head at a moment: media time, wall time (s) and playback rate. */
export interface Place {
  time: number;
  at: number;
  rate: number;
}

/** True when a seek from `last` to `target` at wall time `now` is a live-edge catch-up. */
export function isCatchUp(last: Place | null, target: number, now: number): boolean {
  if (!last) return false;
  const d = target - (last.time + (now - last.at) * last.rate);
  return d >= -JITTER && d <= CATCH_UP_MAX;
}

/** Media time of a frame's first sample. `current`: the video's time now; `ctxNow`/`end`: the
 *  audio context's clock now and just after the frame; `samples` at 16 kHz. The captured
 *  sound runs at the playback rate, so wall seconds count `rate` media seconds. */
export function frameStart(current: number, ctxNow: number, end: number, samples: number, rate: number): number {
  return current - (Math.max(0, ctxNow - end) + samples / 16_000) * rate;
}
