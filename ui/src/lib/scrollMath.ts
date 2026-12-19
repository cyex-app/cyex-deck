// V116-33 Smooth but precise scrolling: the math, no DOM (`smoothScroll.ts` drives the page).
// Wheel input adds to a target that is clamped to the area at once, so the view can never be
// sent past an end. The view closes the gap to the target exponentially: `1 - e^(-rate·dt)` of
// what's left each frame, the same curve at 60, 144 or 360 Hz, never past the target (no
// overshoot, no rubber band), and the last frame lands on it exactly. A notched wheel follows
// slowly (the Lenis feel), a touchpad's pixel steps quickly (light smoothing only).

/** px per wheel notch: Chatterino's `angleDelta().y() * 1.5`, 120 per notch (V103-11). */
export const NOTCH_PX = 180;
/** Follow rate for a notched wheel, per second: the gap shrinks to 1/e every 1/RATE s (~83 ms). */
export const WHEEL_RATE = 12;
/** Follow rate for a touchpad's (or free-spinning wheel's) pixel steps: ~25 ms. */
export const FINE_RATE = 40;
/** Closer than this, the view lands on the target. */
export const LAND_PX = 0.5;
/** Positions this close are the same place (Chatterino's `areClose`), in px. */
const CLOSE = 1;

/** `top` within 0 and `max`; nothing to scroll (`max` below 0) is 0. */
export function clampTop(top: number, max: number): number {
  return Math.min(Math.max(top, 0), Math.max(max, 0));
}

export function atBottom(top: number, max: number): boolean {
  return Math.max(max, 0) - top <= CLOSE;
}

/** Whether a target at `top` can still move `by` px. */
export function moves(top: number, by: number, max: number): boolean {
  return Math.abs(clampTop(top + by, max) - top) > CLOSE;
}

/**
 * Wheel notches in an event, down positive. `wheelDeltaY` is 120 per notch, up positive
 * (Qt's `angleDelta`). 0 when it isn't a notched wheel.
 */
export function notches(wheelDeltaY: number | undefined, deltaY: number, deltaMode: number): number {
  if (deltaMode === 2) return 0;
  let n = 0;
  if (wheelDeltaY) n = wheelDeltaY % 120 === 0 ? -wheelDeltaY / 120 : 0;
  else if (deltaMode === 1) n = deltaY / 3;
  return Math.sign(n) === Math.sign(deltaY) ? n : 0;
}

/** What a wheel event asks for: px down and how fast to follow. Null: leave it to the browser
 *  (a page-at-a-time wheel, no vertical movement). */
export function wheelStep(wheelDeltaY: number | undefined, deltaY: number, deltaMode: number): { px: number; rate: number } | null {
  if (deltaMode === 2 || !deltaY) return null;
  const n = notches(wheelDeltaY, deltaY, deltaMode);
  if (n) return { px: n * NOTCH_PX, rate: WHEEL_RATE };
  // Lines without a notch count: Chromium's 100 px per 3 lines.
  return { px: deltaMode === 1 ? (deltaY * 100) / 3 : deltaY, rate: FINE_RATE };
}

/** A glide of one scroll area: where the view is (unrounded) and where it is headed. */
export interface Glide {
  pos: number;
  to: number;
  rate: number;
  /** Headed for the bottom: stays headed for it while content grows (a busy chat). */
  bottom: boolean;
}

/**
 * The target `by` px further: from the glide's target, so steps add up, or from `top` when
 * nothing plays. Clamped at once. Null when the target can't move that way (the wheel goes on
 * to the area around it).
 */
export function aim(g: Glide | null, top: number, by: number, max: number, rate: number): Glide | null {
  const base = g ? clampTop(g.to, max) : top;
  if (!moves(base, by, max)) return null;
  const to = clampTop(base + by, max);
  return { pos: g ? g.pos : top, to, rate, bottom: atBottom(to, max) };
}

/** Something else moved the view `moved` px (lines put in above, old ones dropping off): the
 *  glide carries on by the same amount from there. */
export function carry(g: Glide, moved: number): Glide {
  return { ...g, pos: g.pos + moved, to: g.bottom ? g.to : g.to + moved };
}

/** One frame `dt` ms after the last: where to put the view, and whether it landed. */
export function step(g: Glide, dt: number, max: number): { glide: Glide; done: boolean } {
  const to = g.bottom ? Math.max(max, 0) : clampTop(g.to, max);
  const k = 1 - Math.exp((-g.rate * Math.max(dt, 0)) / 1000);
  const pos = clampTop(g.pos + (to - g.pos) * k, max);
  const done = Math.abs(to - pos) < LAND_PX;
  return { glide: { ...g, pos: done ? to : pos, to }, done };
}
