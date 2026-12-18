// L148 A video or audio element whose player can't be torn down now: the sound server doesn't
// answer, and WebKitGTK's teardown (and the pause it does for an element taken out of the page)
// waits on it on the page's main thread. It waits here, still in the document, tiny and see-through,
// until the server answers; then `release` runs and the element goes.

import { soundGate } from '../features/player/soundGate.svelte';
import { Lot } from './parkLot';

let box: HTMLElement | null = null;

function parking(): HTMLElement {
  if (!box) {
    box = document.createElement('div');
    box.setAttribute('aria-hidden', 'true');
    box.style.cssText = 'position:fixed;left:0;top:0;width:1px;height:1px;overflow:hidden;opacity:0.01;pointer-events:none;z-index:-1';
  }
  if (!box.isConnected) document.body.append(box);
  return box;
}

export function park(el: HTMLMediaElement, release: () => void): void {
  parking().append(el);
  const done = soundGate.add();
  const off = soundGate.onBack(() => {
    off();
    try {
      release();
    } finally {
      el.remove();
      done();
    }
  });
}

// L151 A switch's old player (parkLot.ts): released once the new one plays.
let lot: Lot | null = null;

function lotFor(): Lot {
  if (lot) return lot;
  const l = new Lot({
    setTimer: (f, ms) => setTimeout(f, ms),
    clearTimer: (t) => clearTimeout(t as ReturnType<typeof setTimeout>),
    idle: (f) => (typeof requestIdleCallback === 'function' ? requestIdleCallback(f, { timeout: 500 }) : setTimeout(f, 50)),
  });
  // Media events don't bubble: caught on the way down. A parked one starting again doesn't count.
  document.addEventListener('playing', (e) => l.size && !box?.contains(e.target as Node) && l.played(), { capture: true });
  window.addEventListener('pagehide', () => l.flush());
  return (lot = l);
}

/** L151 `el`'s player stopped loading; it waits muted in the document and `release` runs once
 *  another player plays (or after 2 s). If the sound server stops answering meanwhile, it
 *  waits for it as `park` does. */
export function handOff(el: HTMLMediaElement, release: () => void): void {
  parking().append(el);
  try {
    el.muted = true;
  } catch {
    // Already torn down.
  }
  const done = soundGate.add();
  lotFor().add(() => {
    if (soundGate.holds(el)) {
      park(el, release);
      return done();
    }
    try {
      release();
    } finally {
      el.remove();
      done();
    }
  });
}
