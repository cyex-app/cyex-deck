// V107-M6 Only part of the chat is drawn: every line stays in the room's data, the list
// draws the newest WINDOW of them. Scrolling up near the top (`nearTop`) draws STEP more; back at the
// bottom it shrinks to WINDOW again. While scrolled up, the window holds its first line
// (`from`), so new lines below and history put in above never move what's drawn.

export const WINDOW = 250;
/** V118-22 Lines drawn while following on Linux, for a list `client` px tall: every line it can show
 *  and a few more. WebKitGTK lays the whole window out for each frame of each moving emote (Chromium
 *  skips what's off screen), so 250 lines of emotes kept the page's main thread busy all the time.
 *  Scrolling up draws older lines as everywhere. */
export function linuxWindow(client: number): number {
  return Math.min(WINDOW, Math.max(LINUX_MIN, Math.ceil(client / LINE_PX) + LINUX_MORE));
}
/** The shortest line there is: the smallest text size, one row. */
const LINE_PX = 16;
const LINUX_MORE = 15;
const LINUX_MIN = 40;

/** V108-C01 A chat that opens (a tab switch) draws only its newest FIRST lines, the rest of the
 *  window a frame later: one emote-spam window of 250 lines (about 1.200 images) took 52-77 ms. */
export const FIRST = 100;
/** V115-S4 Older lines per step: 150 in one task was a long frame; 50 at a time, started earlier
 *  (OLDER_VIEWS), spreads the same lines over several frames. */
export const STEP = 50;
/** V115-S4 Older lines start going in this many list heights before the top. */
export const OLDER_VIEWS = 2;
/** V114 Newer lines per step at the bottom of a capped window (its oldest drop off). */
export const NEWER_STEP = 150;
/** Lines drawn above the one a jump goes to, so it doesn't sit at the very top. */
export const JUMP_MARGIN = 50;
/** V114 Lines drawn at most while chat doesn't follow (scrolled up or paused): a pause in a busy
 *  chat drew every line that came in, up to the whole scrollback (about 30 KB a line). */
export const CAP = 700;
/** Following this long shrinks the window back. */
export const SHRINK_MS = 1500;

type Item = { id: string; ts: number };

/** The window's first line, by id; `ts` finds where it was once that line is gone. */
export type From = { id: string; ts: number } | null;

/** Index of the first drawn line. `null`: the newest `size`. */
export function startOf(list: readonly Item[], from: From, size = WINDOW): number {
  if (!from) return Math.max(0, list.length - size);
  const at = list.findIndex((m) => m.id === from.id);
  if (at !== -1) return at;
  // Gone (dropped off the top, or taken back): the first line that came after it.
  const next = list.findIndex((m) => m.ts >= from.ts);
  return next === -1 ? Math.max(0, list.length - size) : next;
}

const fromAt = (list: readonly Item[], i: number): From => (list[i] ? { id: list[i].id, ts: list[i].ts } : null);

/** Holds the window where it is (scrolled up). */
export function hold(list: readonly Item[], from: From, size = WINDOW): From {
  return from ?? fromAt(list, startOf(list, null, size));
}

/** `step` more older lines, or `undefined` when everything is drawn already. */
export function older(list: readonly Item[], from: From, step = STEP, size = WINDOW): From | undefined {
  const start = startOf(list, from, size);
  if (start <= 0) return undefined;
  return fromAt(list, Math.max(0, start - step));
}

/** V115-S4 Close enough to the top to draw older lines: within OLDER_VIEWS list heights. */
export function nearTop(top: number, client: number): boolean {
  return top < OLDER_VIEWS * client;
}

/** Index after the last drawn line: `cap` lines from the first at most. */
export function endOf(list: readonly Item[], from: From, size = WINDOW, cap = Infinity): number {
  return Math.min(list.length, startOf(list, from, size) + cap);
}

/** A window that includes line `index` (a jump), or `undefined` when it's drawn already. V114 With a
 *  `cap`, a line below the window isn't drawn either. */
export function around(list: readonly Item[], from: From, index: number, margin = JUMP_MARGIN, size = WINDOW, cap = Infinity): From | undefined {
  const start = startOf(list, from, size);
  if (index < 0 || (index >= start && index < start + cap)) return undefined;
  return fromAt(list, Math.max(0, index - margin));
}

/** V114 `step` newer lines for a capped window (its oldest drop off), or `undefined` when nothing
 *  is cut off below it. Never past the newest `cap` lines. */
export function newer(list: readonly Item[], from: From, step = NEWER_STEP, size = WINDOW, cap = Infinity): From | undefined {
  const start = startOf(list, from, size);
  if (start + cap >= list.length) return undefined;
  return fromAt(list, Math.max(0, Math.min(start + step, list.length - cap)));
}
