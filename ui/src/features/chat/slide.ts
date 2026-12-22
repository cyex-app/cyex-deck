// V116-34 New chat lines slide up on a critically damped spring instead of a fresh ease-out per
// batch. A batch that comes mid-slide adds its height to the offset and keeps the velocity, so
// lines glide on without the stop-and-go of restarting curves (the old "inertia stopping"
// jolt). Lines that size in late (emotes, wraps) join the same way instead of jumping. The
// curve is worked out here and handed to the compositor as keyframes (a transform): no script
// per frame, and the same motion at any refresh rate.

/** Spring stiffness, 1/s: settles to 1 % in about 6.6/W s (~240 ms). */
export const W = 28;
/** Offsets smaller than this are done. */
const REST_PX = 0.3;
/** Keyframe spacing, s. The compositor interpolates linearly in between. */
const DT = 1 / 120;

/** The slide's offset (px, lines shown this far below where they are) and velocity (px/s) at `t` (ms). */
export interface Slide {
  x: number;
  v: number;
  t: number;
}

/** Offset and velocity `now` ms into a slide. */
export function at(s: Slide, now: number): { x: number; v: number } {
  const t = Math.max(0, now - s.t) / 1000;
  const b = s.v + W * s.x;
  const e = Math.exp(-W * t);
  return { x: (s.x + b * t) * e, v: (b - W * (s.x + b * t)) * e };
}

/**
 * A slide starting at offset `x` with velocity `v`. Never faster towards 0 than the spring
 * itself would go from there (`-W·x`), so it can't swing past 0: the lines never overshoot.
 */
export function start(x: number, v: number, now: number): Slide {
  const lo = -W * Math.abs(x);
  return { x, v: x > 0 ? Math.max(v, lo) : x < 0 ? Math.min(v, -lo) : 0, t: now };
}

/** The slide as offsets every DT s until it rests, and its length in ms. */
export function keyframes(s: Slide): { offsets: number[]; ms: number } {
  const offsets = [s.x];
  for (let i = 1; i < 240; i++) {
    const p = at(s, s.t + i * DT * 1000);
    offsets.push(p.x);
    if (Math.abs(p.x) < REST_PX && Math.abs(p.v) < REST_PX * W) break;
  }
  offsets[offsets.length - 1] = 0;
  return { offsets, ms: (offsets.length - 1) * DT * 1000 };
}
