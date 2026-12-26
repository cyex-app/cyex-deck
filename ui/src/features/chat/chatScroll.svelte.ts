// V107-R15 Chat scroll state (1.8, C5, V101-15/31, V103-11/12, V107-M6), out of MessageList.
// The list tells it what happened (scrolls, wheel, hover, keys, menus); it says whether chat
// follows, is paused, how many lines came since, which lines are drawn, and what the list
// should do (go to the bottom, draw older lines). The DOM, the slide Animation and the
// ResizeObserver stay in MessageList (V116-34 the slide's spring: slide.ts).
//
// Rules:
// - Only the user leaves the bottom (wheel up, keys, the scrollbar, a jump). Anything else
//   that moves the list while following snaps back down.
// - Following starts again on the way down at the bottom, or when nothing is left to scroll.
// - Paused: hover (unless the mouse rested, V101-15), the pause key, or a menu from this list.
//   Typing counts as resting until the mouse really moves (V108-C04).
// - The list's own height changes (the message box grows, V108-C05): at the bottom it stays
//   there; otherwise the lines just above the box stay where they were.
// - Scrolled up or paused, the drawn window holds; following again for SHRINK_MS shrinks it.
// - V114 Scrolled up or paused, at most CAP lines are drawn. Lines past that wait below: the
//   bottom of the window draws NEWER_STEP newer ones, and following again goes straight to the newest.
// - V108-C01 A chat that opens draws FIRST lines; the list widens it to WINDOW a frame later.
// - The first placement at the bottom ignores the pause (v1.07 t1): a chat that opens under a
//   resting mouse still starts at its newest line.

import { around, CAP, endOf, FIRST, hold, nearTop, newer, older, SHRINK_MS, startOf, WINDOW, type From } from './lineWindow.ts';

type Item = { id: string; ts: number };

/** The list's scroll position, in px. */
export interface Metrics {
  top: number;
  height: number;
  client: number;
}

export interface ScrollOpts {
  pauseOnHover: boolean;
  /** Tenths of a second the mouse rests before chat moves on; 0: never. */
  pauseStillTenths: number;
}

export interface Clock {
  now(): number;
  setTimeout(fn: () => void, ms: number): unknown;
  clearTimeout(t: unknown): void;
}

const realClock: Clock = {
  now: () => performance.now(),
  setTimeout: (fn, ms) => setTimeout(fn, ms),
  clearTimeout: (t) => clearTimeout(t as ReturnType<typeof setTimeout>),
};

export interface ScrollSource<T extends Item> {
  /** What the list shows (filters applied). */
  lines: () => readonly T[];
  /** Every message, to count what came in. */
  messages: () => readonly { id: string }[];
  /** V110-F93 Lines the buffer has cut off its front so far (a running total), to count a burst bigger than the scrollback. */
  dropped?: () => number;
  /** V114-M44 History lines put above so far (a running total): older lines, not ones that came in. */
  above?: () => number;
  /** V118-24 Lines drawn while following; WINDOW without it. */
  window?: () => number;
  /** The window shrank: the list goes back to the bottom if it still follows. */
  onshrink: () => void;
}

/**
 * V110-F93 Lines that arrived after the anchor line. While the anchor is still in the list that is
 * its distance from the end; once the buffer cut it off, `k` (cut-off count plus list length when
 * the anchor was taken) and the running cut-off total `dropped` give the real number.
 */
export function arrived(ms: readonly { id: string }[], id: string, k: number, dropped: number): number {
  for (let i = ms.length - 1; i >= 0; i--) if (ms[i].id === id) return ms.length - 1 - i;
  return Math.max(ms.length, dropped - k + ms.length);
}

/** V110-A-idea Lines cut off the top since the anchor was taken (`d0` = the cut-off total then),
 *  counted only once the anchor itself is gone: the reader's place is lost, not just the oldest lines. */
export function cutSince(ms: readonly { id: string }[], id: string, d0: number, dropped: number): number {
  if (!id || ms.some((m) => m.id === id)) return 0;
  return Math.max(0, dropped - d0);
}

/** What the list should do after a scroll. */
export type Intent = 'bottom' | 'older' | 'newer' | null;

/** Pixels from the bottom that still count as at the bottom. */
const NEAR = 24;

/**
 * V108-C05 Where the list's scrollTop goes when its own height changed from `was` to `now`:
 * at the bottom it stays at the bottom; otherwise it keeps its distance from the bottom, so
 * the lines over the message box stay over it. `was.top` is from before the change: growing,
 * the browser may already have pulled the top back.
 */
export function keepBottom(was: { top: number; client: number }, now: Metrics, atBottom: boolean): number {
  const max = Math.max(0, now.height - now.client);
  if (atBottom) return max;
  return Math.min(max, Math.max(0, was.top + was.client - now.client));
}

export class ChatScroll<T extends Item = Item> {
  #following = $state(true);
  #below = $state(false);
  #hovering = $state(false);
  #still = $state(false);
  #keyHeld = $state(false);
  #menu = $state(false);
  /** V108-F54 A line is picked with the keyboard. */
  #picked = $state(false);
  /** V118-24 Text of this list is selected. */
  #selecting = $state(false);
  #opts = $state.raw<ScrollOpts>({ pauseOnHover: false, pauseStillTenths: 0 });
  /** Last message when the pause began. */
  #pausedAt = $state<string | undefined>();
  /** Last message when following ended. */
  #leftAt = $state<string | undefined>();
  /** V110-F93 `dropped + length` when each anchor was taken (see arrived()). */
  #leftK = 0;
  #pausedK = 0;
  /** The cut-off total when each anchor was taken. */
  #leftD = 0;
  #pausedD = 0;
  #from = $state.raw<From>(null);
  /** V108-C01 Lines drawn when following: FIRST until the list widens it, then WINDOW. */
  #size = $state(FIRST);

  #src: ScrollSource<T>;
  #clock: Clock;
  #stillTimer: unknown;
  #shrinkTimer: unknown;
  #placed = false;
  #growing = false;
  #dragging = false;
  #lastTop = 0;
  /** scrollTop when last measured. */
  #top = 0;
  /** Where the mouse last was, to tell a real move from one Chromium sends after a scroll. */
  #at: string | undefined;
  /** V118-109 The mouse was over the list when the window was hidden. */
  #wasOver = false;
  /** What `#settle` last saw, to act on changes only. */
  #seen = { following: true, paused: false, from: null as From };

  constructor(src: ScrollSource<T>, opts: ScrollOpts, clock: Clock = realClock) {
    this.#src = src;
    this.#opts = opts;
    this.#clock = clock;
  }

  /** New lines are kept in view. */
  get following(): boolean {
    return this.#following;
  }

  get paused(): boolean {
    return (this.#hovering && this.#opts.pauseOnHover && !this.#still) || this.#keyHeld || this.#menu || this.#picked;
  }

  /** Follow new lines now: following, and paused only once placed at the bottom. */
  get sticks(): boolean {
    return this.#following && (!this.paused || !this.#placed);
  }

  /** Lines that came in since chat stopped following (scrolled up or paused). */
  get fresh(): number {
    const id = !this.#following ? this.#leftAt : this.#pausedAt;
    if (!id) return 0;
    return arrived(this.#src.messages(), id, !this.#following ? this.#leftK : this.#pausedK, this.#passed());
  }

  /** V110-A-idea Older lines dropped while you were away, once the line you left at is gone. */
  get cut(): number {
    const away = !this.#following;
    const id = away ? this.#leftAt : this.#pausedAt;
    if (!id) return 0;
    return cutSince(this.#src.messages(), id, away ? this.#leftD : this.#pausedD, this.#src.dropped?.() ?? 0);
  }

  /** V101-31 The "new / Paused / More messages" pill shows. */
  get pill(): boolean {
    if (!this.#below && !this.#cutBelow()) return false;
    if (!this.#following) return true;
    return this.paused && this.#pausedAt !== undefined && this.#src.messages().at(-1)?.id !== this.#pausedAt;
  }

  /** V107-M6 The lines drawn. */
  get drawn(): readonly T[] {
    const shown = this.#src.lines();
    const start = startOf(shown, this.#from, this.#size);
    const end = Math.min(shown.length, start + this.#cap());
    return start > 0 || end < shown.length ? shown.slice(start, end) : shown;
  }

  /** V114 Lines drawn at most now: CAP while scrolled up or paused. */
  #cap(): number {
    return !this.#following || this.paused ? CAP : Infinity;
  }

  /** V114 Lines are cut off below the drawn window. */
  #cutBelow(): boolean {
    const cap = this.#cap();
    if (cap === Infinity) return false;
    const shown = this.#src.lines();
    return endOf(shown, this.#from, this.#size, cap) < shown.length;
  }

  /** V108-C01 Still drawing only the first lines of a chat that opened. */
  get narrow(): boolean {
    return this.#size !== this.#full();
  }

  #full(): number {
    return this.#picked || this.#selecting ? WINDOW : (this.#src.window?.() ?? WINDOW);
  }

  /** V108-C01 The first lines are on screen: draw the whole window (V118-24 on Linux fewer lines, by the
   *  list's height). False when it was already. */
  widen(): boolean {
    const full = this.#full();
    if (this.#size === full) return false;
    this.#size = full;
    return true;
  }

  /** New settings; false (nothing written) when they're the same. MessageList calls this from
   *  an $effect, and `paused` reads #opts while the mouse is over the list: a fresh object on
   *  every run reran it until Svelte gave up (effect_update_depth_exceeded on each press). */
  configure(opts: ScrollOpts): boolean {
    const was = this.#opts;
    if (was.pauseOnHover === opts.pauseOnHover && was.pauseStillTenths === opts.pauseStillTenths) return false;
    this.#opts = opts;
    this.#settle();
    return true;
  }

  /** The mouse came over the list. */
  enter(x?: number, y?: number): void {
    this.#hovering = true;
    this.#at = undefined;
    this.move(x, y);
  }

  /** V101-15 The mouse moved: chat pauses again, until it rests. The same point as before
   *  (lines moved under a resting mouse) isn't a move. */
  move(x?: number, y?: number): void {
    if (x !== undefined) {
      const at = `${x},${y}`;
      if (at === this.#at) return;
      this.#at = at;
      // V118-109 The first move after the window was hidden: the browser never saw it leave.
      if (this.#wasOver) this.#hovering = true;
      this.#wasOver = false;
    }
    this.#still = false;
    this.#clock.clearTimeout(this.#stillTimer);
    const { pauseOnHover, pauseStillTenths } = this.#opts;
    if (pauseOnHover && pauseStillTenths)
      this.#stillTimer = this.#clock.setTimeout(() => {
        this.#still = true;
        this.#settle();
      }, pauseStillTenths * 100);
    this.#settle();
  }

  exit(): void {
    this.#hovering = false;
    this.#wasOver = false;
    this.#at = undefined;
    this.#still = false;
    this.#clock.clearTimeout(this.#stillTimer);
    this.#settle();
  }

  /** V118-109 The window is minimized or in the tray: a mouse over the list doesn't count, or chat
   *  would stay paused and draw every line up to CAP. Shown again, it counts once it moves. */
  hidden(): void {
    this.#wasOver ||= this.#hovering;
    this.#hovering = false;
    this.#keyHeld = false;
    this.#clock.clearTimeout(this.#stillTimer);
    this.#settle();
  }

  /** C5 The pause key is down or up. */
  key(held: boolean): void {
    if (held === this.#keyHeld) return;
    this.#keyHeld = held;
    this.#settle();
  }

  /** V108-C04 The user typed: a hover pause lets go, as if the mouse rested, until it moves. */
  typed(): void {
    if (!this.#hovering || this.#still) return;
    this.#clock.clearTimeout(this.#stillTimer);
    this.#still = true;
    this.#settle();
  }

  /** A menu opened from this list is open. */
  menu(open: boolean): void {
    this.#menu = open;
    this.#settle();
  }

  /** V108-F54 A line is picked with the keyboard (or not any more): chat holds still like on hover. */
  pick(on: boolean): void {
    if (on === this.#picked) return;
    this.#picked = on;
    this.#whole(on);
    this.#settle();
  }

  /** V118-24 Text of the list is selected (or not any more): with a smaller window, the lines new ones
   *  push up would leave the page, and the selection with them, much sooner than elsewhere. */
  select(on: boolean): void {
    if (on === this.#selecting) return;
    this.#selecting = on;
    this.#whole(on);
  }

  /** Draws the whole window at once, where it is smaller. It shrinks again in `widen`. */
  #whole(on: boolean): void {
    if (on && this.#src.window) this.#size = WINDOW;
  }

  /** The user drags the scrollbar. */
  drag(on: boolean): void {
    this.#dragging = on;
  }

  /** Wheel up, keys up, while there's something to scroll. */
  leave(): void {
    this.#follow(false);
  }

  /** The list was measured (after it moved itself). */
  measured(m: Metrics): void {
    this.#below = m.top + m.client < m.height - NEAR;
    this.#top = m.top;
  }

  /** V108-C05 The list's own height changed (`m` is after, `was` its height before): where its
   *  scrollTop goes. At the bottom, also paused there, it stays at the bottom. */
  resized(m: Metrics, was: number): number {
    return keepBottom({ top: this.#top, client: was }, m, !this.#below || this.sticks);
  }

  /** A scroll event. Says whether to go back to the bottom or draw older lines. */
  scrolled(m: Metrics): Intent {
    this.measured(m);
    const down = m.top >= this.#lastTop;
    this.#lastTop = m.top;
    let out: Intent = null;
    // V114 The bottom of a capped window: newer lines, not the newest.
    if (!this.#below && down && this.#cutBelow()) return this.#newer() ? 'newer' : null;
    if (!this.#below && (down || m.height <= m.client)) this.#follow(true);
    else if (this.#dragging) this.#follow(false);
    else if (this.#following && !this.paused) out = 'bottom';
    if (!this.#following && nearTop(m.top, m.client) && this.#older()) out = 'older';
    return out;
  }

  /** The older (or V114 newer) lines from a scroll are on screen. */
  grew(): void {
    this.#growing = false;
  }

  /** The list reached the bottom with something to scroll (v1.07 t1). */
  landed(): void {
    this.#placed = true;
  }

  /** The pill: back to the newest line, unpaused. */
  toNewest(): void {
    this.#hovering = false;
    this.#keyHeld = false;
    this.#follow(true);
  }

  /** V107-M6 A jump to a line that isn't drawn: draws it. False when there's nothing to draw. */
  drawAround(id: string): boolean {
    const shown = this.#src.lines();
    const next = around(shown, this.#from, shown.findIndex((m) => m.id === id), undefined, this.#size, this.#cap());
    if (next === undefined) return false;
    this.#from = next;
    // V114 The jump leaves the bottom anyway (jumped()); leaving now keeps the window capped, or
    // a line far up would draw everything below it for a frame.
    this.#follow(false);
    return true;
  }

  /** The list jumped to a line: following would snap straight back down. */
  jumped(): void {
    this.#follow(false);
  }

  /** V110-U6 The page is visible again: a window waiting out SHRINK_MS (its timer was held back
   *  while hidden) shrinks now, on the first frame, instead of keeping the extra lines drawn. */
  shown(): void {
    if (this.#shrinkTimer === undefined) return;
    this.#clock.clearTimeout(this.#shrinkTimer);
    this.#shrinkTimer = undefined;
    this.#from = null;
    this.#settle();
    this.#src.onshrink();
  }

  dispose(): void {
    this.#clock.clearTimeout(this.#stillTimer);
    this.#clock.clearTimeout(this.#shrinkTimer);
  }

  #older(): boolean {
    if (this.#growing) return false;
    const next = older(this.#src.lines(), this.#from, undefined, this.#size);
    if (next === undefined) return false;
    this.#growing = true;
    this.#from = next;
    this.#settle();
    return true;
  }

  /** V114 NEWER_STEP newer lines at the bottom of a capped window. */
  #newer(): boolean {
    if (this.#growing) return false;
    const next = newer(this.#src.lines(), this.#from, undefined, this.#size, CAP);
    if (next === undefined) return false;
    this.#growing = true;
    this.#from = next;
    this.#settle();
    return true;
  }

  #follow(on: boolean): void {
    this.#following = on;
    if (on) this.#leftAt = undefined;
    else if (this.#leftAt === undefined) {
      this.#leftAt = this.#src.messages().at(-1)?.id ?? '';
      this.#leftK = this.#mark();
      this.#leftD = this.#src.dropped?.() ?? 0;
    }
    this.#settle();
  }

  #mark(): number {
    return this.#passed() + this.#src.messages().length;
  }

  /** V114-M44 Lines cut off less history put above: with the list's length, every line that came in. */
  #passed(): number {
    return (this.#src.dropped?.() ?? 0) - (this.#src.above?.() ?? 0);
  }

  /** Keeps what hangs on following, paused and the window in step. */
  #settle(): void {
    const following = this.#following;
    const paused = this.paused;
    const last = this.#seen;
    if (!paused) this.#pausedAt = undefined;
    else if (this.#pausedAt === undefined) {
      this.#pausedAt = this.#src.messages().at(-1)?.id ?? '';
      this.#pausedK = this.#mark();
      this.#pausedD = this.#src.dropped?.() ?? 0;
    }
    // Scrolled up or paused: what's drawn stays put.
    if ((following !== last.following || (following && paused !== last.paused)) && (!following || paused))
      this.#from = hold(this.#src.lines(), this.#from, this.#size);
    // V114 Following again with lines cut off below the capped window: straight to the newest.
    if (following && !paused && (following !== last.following || paused !== last.paused) && this.#from) {
      const shown = this.#src.lines();
      if (endOf(shown, this.#from, this.#size, CAP) < shown.length) {
        this.#from = null;
        this.#src.onshrink();
      }
    }
    const from = this.#from;
    // Back at the bottom for a moment: only the newest lines stay drawn.
    if (following !== last.following || paused !== last.paused || from !== last.from) {
      this.#clock.clearTimeout(this.#shrinkTimer);
      this.#shrinkTimer = undefined;
      if (following && !paused && from)
        this.#shrinkTimer = this.#clock.setTimeout(() => {
          this.#shrinkTimer = undefined;
          this.#from = null;
          this.#settle();
          this.#src.onshrink();
        }, SHRINK_MS);
    }
    this.#seen = { following, paused, from };
  }
}
