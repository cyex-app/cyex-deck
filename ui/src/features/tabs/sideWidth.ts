// V116-15 The width of a tab bar down the left or right side: dragged on its inner edge,
// 0 stored = the default (which a left bar lines up with the header's divider). Pure.

/** Narrowest: the live dot, a few letters and the close button. */
export const SIDE_MIN = 72;
/** The most a drag can store; the window caps it lower (`sideMax`). */
export const SIDE_HARD_MAX = 640;
/** Share of the window a side bar may take. */
const SHARE = 0.4;
/** What the main area keeps whatever the bar does. */
export const MAIN_MIN = 320;
/** Arrow keys on the handle. */
export const KEY_STEP = 8;
export const KEY_STEP_BIG = 32;

/** Widest the bar can be in a window `win` px wide: 40 % of it, and the main area keeps its minimum. */
export function sideMax(win: number): number {
  const byShare = Math.floor(win * SHARE);
  const byMain = win - MAIN_MIN;
  return Math.max(SIDE_MIN, Math.min(SIDE_HARD_MAX, byShare, byMain));
}

export function clampSide(w: number, win: number): number {
  if (!Number.isFinite(w)) return SIDE_MIN;
  return Math.round(Math.min(Math.max(w, SIDE_MIN), sideMax(win)));
}

/** The width the bar is drawn at: the stored one clamped to this window, else the default. */
export function sideWidth(stored: number, fallback: number | undefined, win: number): number | undefined {
  return stored > 0 ? clampSide(stored, win) : fallback;
}

/** A drag from `start` (bar width at the press): a left bar grows with the pointer going right,
 * a right bar going left. */
export function draggedWidth(side: 'left' | 'right', start: number, dx: number, win: number): number {
  return clampSide(side === 'left' ? start + dx : start - dx, win);
}

/** Arrow keys on the handle: the one pointing away from the bar widens it. Null for other keys. */
export function keyedWidth(side: 'left' | 'right', key: string, now: number, win: number, big: boolean): number | null {
  const step = big ? KEY_STEP_BIG : KEY_STEP;
  const grow = side === 'left' ? 'ArrowRight' : 'ArrowLeft';
  const shrink = side === 'left' ? 'ArrowLeft' : 'ArrowRight';
  if (key === grow) return clampSide(now + step, win);
  if (key === shrink) return clampSide(now - step, win);
  return null;
}
