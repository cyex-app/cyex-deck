// L148 A video or audio element whose player can't be torn down now: the sound server doesn't
// answer, and WebKitGTK's teardown (and the pause it does for an element taken out of the page)
// waits on it on the page's main thread. It waits here, still in the document, tiny and see-through,
// until the server answers; then `release` runs and the element goes.

import { soundGate } from '../features/player/soundGate.svelte';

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
