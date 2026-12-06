// V113-03 A jump to a line (Shift+click on a reply's header) scrolls there in a short ease-out
// instead of cutting. The length grows a little with the distance and is capped, so a far jump
// never takes long; Reduce motion jumps at once.

/** The shortest and longest a jump's scroll takes, in ms. */
export const SLIDE_MIN_MS = 200;
export const SLIDE_MAX_MS = 320;

/** How long to scroll `distance` px (either way); 0 jumps at once. */
export function slideMs(distance: number, calm: boolean): number {
  const d = Math.abs(distance);
  if (calm || !(d >= 1)) return 0;
  return Math.round(Math.min(SLIDE_MAX_MS, SLIDE_MIN_MS + d / 20));
}

/** Ease-out (cubic): 0 at the start, 1 at the end. */
export function easeOut(p: number): number {
  const t = 1 - Math.min(1, Math.max(0, p));
  return 1 - t * t * t;
}

/** The share of what is still left to scroll that this frame covers, going from progress
 *  `prev` to `now` (both 0..1). Aiming at where the line is each frame keeps the slide on
 *  target while the layout shifts under it. */
export function stepShare(prev: number, now: number): number {
  const left = 1 - easeOut(prev);
  return left <= 0 ? 1 : (easeOut(now) - easeOut(prev)) / left;
}
