// V114-02 A moving emote's first loop ran fast: Chromium starts its clock on the first frames and,
// once the rest of the file is in, plays the late frames back to back to catch up. A moving emote
// not loaded yet shows its still frame; its file loads off screen (never painted, so its clock
// doesn't start) and the moving picture takes over from its first frame.

import { SvelteSet } from 'svelte/reactivity';

/** Moving pictures fully loaded in this window. */
const loaded = new SvelteSet<string>();
const loading = new Set<string>();
/** Past this many the older half goes (a long session's pictures, mostly out of the cache by then).
 *  V114 Only the older half: clearing all of it put every moving emote on screen back to its still. */
export const MAX = 4000;

/** The picture to show now: the moving one once its file is in, else the still. */
export function firstLoop(moving: string, still: string): string {
  return moving === still || loaded.has(moving) ? moving : still;
}

/** Loads the moving picture off screen; called once its still is near the view (lazy). */
export function fetchMoving(moving: string): void {
  if (loaded.has(moving) || loading.has(moving)) return;
  if (loaded.size >= MAX) {
    let drop = loaded.size - MAX / 2;
    for (const k of [...loaded]) {
      if (drop-- <= 0) break;
      loaded.delete(k);
    }
  }
  loading.add(moving);
  const img = new Image();
  // A failed load hands over too: the picture then fails as it did before.
  img.onload = img.onerror = () => {
    loading.delete(moving);
    loaded.add(moving);
  };
  img.src = moving;
}
