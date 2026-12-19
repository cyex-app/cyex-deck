// V116-33 Smooth but precise wheel scrolling (math in `scrollMath.ts`). One wheel listener on
// the window takes wheel turns over anything that can scroll that way and owns that area's
// scrollTop until the view lands: one frame loop for all areas, running only while something
// moves. Settings always glide (`[data-glide]`); everywhere else only with Smooth scrolling on.
// Left to the browser: Reduce motion (instant), Ctrl zoom, Shift and sideways turns, page-at-a-
// time wheels, parts that use the wheel themselves (they call `preventDefault`). A press, a
// key or a scroll by anything else (a jump, the scrollbar) ends a glide where it is; areas
// marked `data-glide="carry"` (chat: lines put in above or dropping off) carry on instead.

import { reduced } from './motion';
import { aim, carry, clampTop, type Glide, moves, step, wheelStep } from './scrollMath';

/** `last`: scrollTop after our last write, to tell when something else moved the view. */
type Run = { glide: Glide; last: number };

const runs = new Map<Element, Run>();
let loop = 0;
let then = 0;
/** Smooth scrolling everywhere, not only in `[data-glide]` areas. */
let everywhere = false;

/** Turns that come quickly, with the pointer still, stay with the area the first one
 * scrolled: a list that reaches its end doesn't hand the rest of a fast spin to the page around it. */
const LATCH_MS = 500;
const LATCH_PX = 10;
type Latch = { el: WeakRef<Element>; x: number; y: number; until: number };
let latch: Latch | null = null;

const SCROLLS = new Set(['auto', 'scroll', 'overlay']);

/** Always on (Settings glide); `all` adds every other area. Returns the stop. */
export function startSmoothScroll(all: boolean): () => void {
  everywhere = all;
  addEventListener('wheel', onwheel, { passive: false });
  addEventListener('pointerdown', stopAll, { capture: true, passive: true });
  addEventListener('keydown', stopAll, { capture: true, passive: true });
  const mq = typeof matchMedia === 'function' ? matchMedia('(prefers-reduced-motion: reduce)') : null;
  const calm = () => reduced() && stopAll();
  mq?.addEventListener('change', calm);
  return () => {
    mq?.removeEventListener('change', calm);
    removeEventListener('wheel', onwheel);
    removeEventListener('pointerdown', stopAll, { capture: true });
    removeEventListener('keydown', stopAll, { capture: true });
    stopAll();
    latch = null;
  };
}

/** Code that jumps an area (to the bottom, to a line) ends its glide first. */
export function stopScroll(el: Element): void {
  runs.delete(el);
}

/** V116-34 A glide headed for the bottom of `el` is under way: it keeps to the bottom by
 *  itself, so stick-to-bottom leaves the view to it. */
export function glidingToEnd(el: Element): boolean {
  return runs.get(el)?.glide.bottom ?? false;
}

function stopAll() {
  runs.clear();
  cancelAnimationFrame(loop);
  loop = 0;
}

function onwheel(e: WheelEvent) {
  if (reduced() || e.defaultPrevented || e.ctrlKey || e.shiftKey || Math.abs(e.deltaX) > Math.abs(e.deltaY)) return;
  const s = wheelStep((e as WheelEvent & { wheelDeltaY?: number }).wheelDeltaY, e.deltaY, e.deltaMode);
  const target = e.target;
  if (!s || !(target instanceof Element) || target.matches('input[type="number"]:focus')) return;
  const now = performance.now();
  const held = latched(e, target, now);
  const el = held?.el.deref() ?? scroller(target, s.px);
  if (!el || (!everywhere && !el.closest('[data-glide]'))) return;
  e.preventDefault();
  latch = held
    ? { ...held, until: now + LATCH_MS }
    : { el: new WeakRef(el), x: e.clientX, y: e.clientY, until: now + LATCH_MS };
  const max = el.scrollHeight - el.clientHeight;
  const run = runs.get(el);
  const g = aim(run?.glide ?? null, el.scrollTop, s.px, max, s.rate);
  if (!g) return;
  runs.set(el, { glide: g, last: run?.last ?? el.scrollTop });
  if (!loop) {
    then = now;
    loop = requestAnimationFrame(tick);
  }
}

function latched(e: WheelEvent, target: Element, now: number): Latch | null {
  if (!latch || now >= latch.until) return null;
  if (Math.abs(e.clientX - latch.x) > LATCH_PX || Math.abs(e.clientY - latch.y) > LATCH_PX) return null;
  return latch.el.deref()?.contains(target) ? latch : null;
}

/** The nearest area from the pointer up that can still scroll `px` (from its glide's target).
 *  The style first: it rules out most parents without reading their sizes. */
function scroller(from: Element, px: number): Element | null {
  for (let el: Element | null = from; el; el = el.parentElement) {
    const style = getComputedStyle(el);
    if (!SCROLLS.has(style.overflowY)) continue;
    const max = el.scrollHeight - el.clientHeight;
    if (max < 1) continue;
    const base = runs.get(el)?.glide.to ?? el.scrollTop;
    if (moves(clampTop(base, max), px, max)) return el;
    if (style.overscrollBehaviorY !== 'auto') return null;
  }
  return null;
}

function tick(now: number) {
  loop = 0;
  const dt = Math.min(now - then, 100);
  then = now;
  for (const [el, run] of runs) {
    if (!el.isConnected) {
      runs.delete(el);
      continue;
    }
    const top = el.scrollTop;
    if (Math.abs(top - run.last) > 1) {
      // Moved by something else: a jump or the scrollbar ends the glide; chat carries on.
      if (!(el as HTMLElement).closest('[data-glide="carry"]')) {
        runs.delete(el);
        continue;
      }
      run.glide = carry(run.glide, top - run.last);
    }
    const f = step(run.glide, dt, el.scrollHeight - el.clientHeight);
    run.glide = f.glide;
    el.scrollTop = f.glide.pos;
    run.last = el.scrollTop;
    if (f.done) runs.delete(el);
  }
  if (runs.size) loop = requestAnimationFrame(tick);
}
