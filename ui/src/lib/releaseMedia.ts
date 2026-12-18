// L1 A <video> or <audio> that goes away lets go of its stream at once: paused, no
// source, reloaded empty. Otherwise its decoder and buffers stay until the element is
// collected, which can be much later.

import { soundGate } from '../features/player/soundGate.svelte';
import { park } from './park';

/** Svelte action: `<video use:releaseMedia>`. */
export function releaseMedia(el: HTMLMediaElement): { destroy(): void } {
  const release = () => {
    try {
      el.pause();
      el.removeAttribute('src');
      el.srcObject = null;
      el.load();
    } catch {
      // Already torn down.
    }
  };
  return {
    destroy() {
      // L148 Not while the sound server doesn't answer: it waits until then (park.ts). L165 Unless
      // its pipeline never had a sink on that server.
      if (soundGate.holds(el)) park(el, release);
      else release();
    },
  };
}
