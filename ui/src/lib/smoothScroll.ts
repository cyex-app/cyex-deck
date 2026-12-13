// V103-11 Smooth scrolling in every scrollable area, Chatterino's way (`scrollMath.ts`).
// A root effect runs it while the setting is on, so a change applies at once. While on,
// one wheel listener on the window takes notched wheel turns over anything that can scroll
// that way. Touchpads, Ctrl zoom, sideways turns and parts that use the wheel themselves
// (they call `preventDefault`) stay with the browser. Off, nothing listens. WebView2's own
// animation is always off (`--disable-smooth-scrolling`), so keys and the scrollbar jump, as
// in Chatterino.
// V115-S1 Who moves the view through the glide: 'engine' hands each notch to the browser
// (`scrollTo` with `smooth`), which animates it on the compositor where the area has its own
// layer, so no script runs per frame. 'script' is the V103-11 frame loop: Chatterino's exact
// curve, but it writes scrollTop and reads the sizes on the main thread every frame. WebKitGTK
// (Linux) keeps 'script': without scroll anchoring the chat moves the view itself as older
// lines go in, which ends a browser glide; the loop carries on from there.

import { reduced } from './motion';
import { platform } from './platform';
import { aim, atBottom, carry, clampTop, ENGINE_MS, frame, type Glide, type Heading, heading, moves, NOTCH_PX, notches } from './scrollMath';

export type GlideBy = 'engine' | 'script';

/** V115-S1 For A/B: `localStorage['cyex.wheelGlide'] = 'script'` (or 'engine') picks one at the
 *  next start (the setting off and on, or a reload). Not a setting. */
const GLIDE_KEY = 'cyex.wheelGlide';

/** `last`: where the view was put, to tell when something else moved it. */
type Run = { glide: Glide; last: number };

let by: GlideBy = 'engine';
/** 'script': glides in flight, one frame loop per window. */
const runs = new Map<Element, Run>();
let loop = 0;
/** 'engine': notches handed to the browser. */
const aims = new Map<Element, Heading>();

/** Turns that come quickly, with the pointer still, stay with the area the first one
 * scrolled, as in the browser: a list that reaches its end doesn't hand the rest of a fast
 * spin to the page around it. */
const LATCH_MS = 500;
const LATCH_PX = 10;
/** Weak, so a closed chat isn't kept alive by the last turn over it. */
type Latch = { el: WeakRef<Element>; x: number; y: number; until: number };
let latch: Latch | null = null;

/** V115-S1 The last lookup, by the element under the pointer: a spin over one card or line
 *  walks its parents once, not per notch. Short-lived, as an area's overflow can change. */
const FOUND_MS = 1000;
type Found = { target: WeakRef<Element>; el: WeakRef<Element>; down: boolean; until: number };
let found: Found | null = null;

const SCROLLS = new Set(['auto', 'scroll', 'overlay']);

function pick(): GlideBy {
  try {
    const v = localStorage.getItem(GLIDE_KEY);
    if (v === 'engine' || v === 'script') return v;
  } catch {
    // No storage: the default.
  }
  // L154 WebKitGTK keeps the frame loop whatever `CSS.supports` says: its browser glide is a
  // main-thread animation too, and a chat moving the view (older lines in) ends it.
  if (platform.os === 'linux') return 'script';
  return typeof CSS !== 'undefined' && CSS.supports('overflow-anchor', 'auto') ? 'engine' : 'script';
}

export function startSmoothScroll(): () => void {
  by = pick();
  addEventListener('wheel', onwheel, { passive: false });
  addEventListener('pointerdown', stopAll, { capture: true, passive: true });
  // V110-F91 Reduce motion turning on ends a glide in flight.
  const mq = typeof matchMedia === 'function' ? matchMedia('(prefers-reduced-motion: reduce)') : null;
  const calm = () => reduced() && stopAll();
  mq?.addEventListener('change', calm);
  return () => {
    mq?.removeEventListener('change', calm);
    removeEventListener('wheel', onwheel);
    removeEventListener('pointerdown', stopAll, { capture: true });
    stopAll();
    latch = null;
    found = null;
  };
}

/** Code that jumps an area (to the bottom, to a line) ends its glide first. */
export function stopScroll(el: Element): void {
  runs.delete(el);
  if (aims.has(el)) halt(el, aims.get(el)!);
}

/** A press (the scrollbar, a button) leaves every glide where it is. */
function stopAll() {
  for (const [el, h] of aims) halt(el, h);
  if (!runs.size) return;
  runs.clear();
  cancelAnimationFrame(loop);
  loop = 0;
}

/** V115-S1 A browser glide still on its way stops where the view is. */
function halt(el: Element, h: Heading) {
  aims.delete(el);
  if (performance.now() < h.until && el.isConnected) el.scrollTo({ top: el.scrollTop, behavior: 'instant' });
}

function onwheel(e: WheelEvent) {
  // V110-F91 With Reduce motion on the wheel scrolls natively, no glide.
  if (reduced()) return;
  if (e.defaultPrevented || e.ctrlKey || e.shiftKey || Math.abs(e.deltaX) > Math.abs(e.deltaY)) return;
  const n = notches((e as WheelEvent & { wheelDeltaY?: number }).wheelDeltaY, e.deltaY, e.deltaMode);
  const target = e.target;
  if (!n || !(target instanceof Element) || target.matches('input[type="number"]:focus')) return;
  const px = n * NOTCH_PX;
  const now = performance.now();
  const held = latched(e, target, now);
  const el = held?.el.deref() ?? lookup(target, px, now);
  if (!el) return;
  e.preventDefault();
  latch = held
    ? { ...held, until: now + LATCH_MS }
    : { el: new WeakRef(el), x: e.clientX, y: e.clientY, until: now + LATCH_MS };
  if (by === 'engine') steer(el, px, now);
  else glide(el, px, now);
}

function latched(e: WheelEvent, target: Element, now: number): Latch | null {
  if (!latch || now >= latch.until) return null;
  if (Math.abs(e.clientX - latch.x) > LATCH_PX || Math.abs(e.clientY - latch.y) > LATCH_PX) return null;
  return latch.el.deref()?.contains(target) ? latch : null;
}

/** Where a glide in flight is headed, else where the view is. */
function base(el: Element, now: number): number {
  if (by === 'engine') return heading(aims.get(el), el.scrollTop, now);
  const run = runs.get(el);
  return run ? run.glide.to : el.scrollTop;
}

/** V115-S1 `scroller`, reusing the last answer for the same element and direction. */
function lookup(target: Element, px: number, now: number): Element | null {
  const down = px > 0;
  if (found && now < found.until && found.down === down && found.target.deref() === target) {
    const el = found.el.deref();
    if (el?.isConnected && moves(base(el, now), px, el.scrollHeight - el.clientHeight)) return el;
  }
  const el = scroller(target, px, now);
  found = el ? { target: new WeakRef(target), el: new WeakRef(el), down, until: now + FOUND_MS } : null;
  return el;
}

/** The nearest area from the pointer up that can still scroll `px`. The style first: it rules
 *  out most parents without reading their sizes. */
function scroller(from: Element, px: number, now: number): Element | null {
  for (let el: Element | null = from; el; el = el.parentElement) {
    const style = getComputedStyle(el);
    if (!SCROLLS.has(style.overflowY)) continue;
    const max = el.scrollHeight - el.clientHeight;
    if (max < 1) continue;
    if (moves(base(el, now), px, max)) return el;
    if (style.overscrollBehaviorY !== 'auto') return null;
  }
  return null;
}

/** V115-S1 'engine': the browser glides to the target; notches add to it (`heading`). */
function steer(el: Element, px: number, now: number) {
  for (const [x, h] of aims) if (now >= h.until || !x.isConnected) aims.delete(x);
  const top = el.scrollTop;
  const max = el.scrollHeight - el.clientHeight;
  const to = clampTop(heading(aims.get(el), top, now) + px, max);
  const h = { from: top, to, until: now + ENGINE_MS };
  aims.set(el, h);
  el.scrollTo({ top: to, behavior: 'smooth' });
  if (atBottom(to, max)) el.addEventListener('scrollend', () => toEnd(el, h), { once: true });
}

/** V115-S1 A glide to the bottom of an area that grew meanwhile (a busy chat) goes on to the new
 *  bottom, as the frame loop's did (`carry`). Not when something else moved the view. */
function toEnd(el: Element, h: Heading) {
  if (aims.get(el) !== h || Math.abs(el.scrollTop - h.to) > 1) return;
  const max = el.scrollHeight - el.clientHeight;
  if (atBottom(el.scrollTop, max)) return;
  aims.set(el, { from: el.scrollTop, to: max, until: performance.now() + ENGINE_MS });
  el.scrollTo({ top: max, behavior: 'smooth' });
}

function glide(el: Element, px: number, now: number) {
  const max = el.scrollHeight - el.clientHeight;
  const run = runs.get(el);
  const g = aim(run ? carry(run.glide, el.scrollTop - run.last, max) : null, el.scrollTop, px, max, now);
  if (!g) return;
  runs.set(el, { glide: g, last: el.scrollTop });
  loop ||= requestAnimationFrame(tick);
}

function tick() {
  loop = 0;
  const now = performance.now();
  for (const [el, run] of runs) {
    if (!el.isConnected) {
      runs.delete(el);
      continue;
    }
    const max = el.scrollHeight - el.clientHeight;
    run.glide = carry(run.glide, el.scrollTop - run.last, max);
    const f = frame(run.glide, now, max);
    el.scrollTop = f.top;
    run.last = el.scrollTop;
    if (f.done) runs.delete(el);
  }
  if (runs.size) loop = requestAnimationFrame(tick);
}
