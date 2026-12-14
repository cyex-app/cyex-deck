// V116-04 The Reply button sits right after the message's last character, not on the row's far
// right: in a wide chat the pointer stays near the text. It hangs from an empty inline anchor
// (no width, no text), so it takes no room: the line never rewraps or grows when it shows.
// Where it would not fit after the text (the text ends at the row's right edge, or under the
// Pin bar), it docks on the row's top right instead, glued to the Pin bar like before.

type Box = { left: number; top: number; right: number; bottom: number; height: number };

/** The button's hit area (its plate is 20px inside it). */
export const REPLY_W = 24;
export const REPLY_H = 24;
/** Room between the last character and the button. */
export const REPLY_GAP = 3;
/** Kept clear at the line's right edge (the scrollbar's side). */
export const REPLY_EDGE = 4;

export type Spot = 'end' | 'dock';

/** Where the button goes: after the text (`end`) when it fits on that row without touching the
 *  line's right edge or the Pin bar, else docked on the top right. Pure: rects in, choice out. */
export function replySpot(end: Box, line: Box, bar: Box | null): Spot {
  // An anchor the browser couldn't place (not laid out): the safe place.
  if (end.height <= 0) return 'dock';
  const left = end.left + REPLY_GAP;
  const right = left + REPLY_W;
  if (right > line.right - REPLY_EDGE) return 'dock';
  if (!bar) return 'end';
  const top = end.top + end.height / 2 - REPLY_H / 2;
  const bottom = top + REPLY_H;
  const hits = right > bar.left && left < bar.right && bottom > bar.top && top < bar.bottom;
  return hits ? 'dock' : 'end';
}

/** Svelte action on the Reply button: one measure when it appears (only the hovered or
 *  keyboard-picked line has one), nothing per line at rest. */
export function replyPlace(btn: HTMLElement): void {
  const anchor = btn.parentElement;
  const line = anchor?.closest<HTMLElement>('.line');
  if (!anchor || !line) return;
  const bar = line.querySelector(':scope > .acts');
  const spot = replySpot(anchor.getBoundingClientRect(), line.getBoundingClientRect(), bar?.getBoundingClientRect() ?? null);
  if (spot === 'dock') anchor.dataset.dock = bar ? 'bar' : 'alone';
}
