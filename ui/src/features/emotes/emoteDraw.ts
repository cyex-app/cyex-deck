// V113-25 The text size and emote scale a chat draws at, for the emote file pick (emoteFile.ts).
// A chat with its own look (a tab's sizes, V108-N19; the overlay's scale) sets it; elsewhere
// emotes follow Settings.

import { getContext, setContext } from 'svelte';

export interface EmoteDraw {
  /** Text size, CSS px. */
  fontPx: number;
  /** Emote scale, 1 = 100 %. */
  scale: number;
}

const KEY = Symbol('emote-draw');

/** Call during component setup; `read` is called when emotes draw, so it may read state. */
export function setEmoteDraw(read: () => EmoteDraw): void {
  setContext(KEY, read);
}

/** The nearest chat's reader, if one set it. Call during component setup. */
export function getEmoteDraw(): (() => EmoteDraw) | undefined {
  return getContext<(() => EmoteDraw) | undefined>(KEY);
}
