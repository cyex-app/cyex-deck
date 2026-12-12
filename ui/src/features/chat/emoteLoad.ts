// What a chat emote's picture tells once it loaded, for ChatEmote.svelte and plain emotes
// (plainEmote.svelte.ts, V114-M50).

import type { Layer } from '../../ipc/bindings/Layer';
import { height1x, sizeShare, smallSeen, smallShare } from '../emotes/drawSize';
import { isSmiley, smiley1x, smileys } from '../emotes/smiley';

/** V110-N18 A Twitch smiley draws a bit smaller; known after its first picture loads. */
export function noteSmiley(img: HTMLImageElement, id: string): void {
  const src = img.currentSrc || img.src;
  if (!isSmiley(src, img.naturalHeight)) return;
  // V113-27 Drawn at its own 1x height (emotes.css --sh).
  const h = smiley1x(src, img.naturalHeight) ?? 18;
  smileys.set(id, h);
  img.style.setProperty('--sh', `${h}px`);
  img.classList.add('smiley');
}

/** V111-44 A 7TV, BTTV or FFZ picture smaller than a full emote draws at its own size; the
 *  zero-width emotes on it follow, so they stay over it. */
export function noteSmall(img: HTMLImageElement, e: Layer): void {
  const h = height1x(e.provider, img.currentSrc || img.src, img.naturalHeight);
  const share = h == null ? null : smallShare(e.provider, h);
  if (share == null) return;
  smallSeen.set(`${e.provider}:${e.id}`, share);
  const now = Math.min(sizeShare(e.provider, e.size), share);
  for (const el of img.closest('.emote-wrap')?.querySelectorAll<HTMLElement>('img.emote') ?? [img]) {
    el.style.setProperty('--eh', String(now));
    el.classList.toggle('short', now < 1);
  }
}
