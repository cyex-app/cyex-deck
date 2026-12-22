// Image URLs for emotes and cheermotes. Providers and ids come from Rust (1.8, 1.40).
// One URL per picture (V105-08): a srcset lets Chromium swap in a bigger copy it has cached
// (after a hover preview), and that copy animates on its own clock.

import type { Cheermote } from '../../ipc/bindings/Cheermote';
import type { CheerTier } from '../../ipc/bindings/CheerTier';
import type { Provider } from '../../ipc/bindings/Provider';
import type { Theme } from '../../ipc/bindings/Theme';
import { type Scale } from '../../lib/scale.ts';
import { cdnText, cdnUrl, sevenTvEmote } from '../../lib/sevenTvCdn.ts';
import { saved } from './saved.ts';

export interface Img {
  src: string;
}

/** How a picture moves. */
export interface Motion {
  /** The provider has a moving version (7TV, FFZ need to know). */
  animated?: boolean;
  /** E2 Show the still frame. */
  still?: boolean;
}

export interface Frames extends Motion {
  /** Picture scale, from `density`. */
  scale: Scale;
}

/** V105-08 One badge picture for the scale. */
export function badgeSrc(b: { image1x: string; image2x: string; image4x: string }, scale: Scale): string {
  // V116-16 7TV badges from the picked host (other badges pass through).
  return cdnUrl(scale === 1 ? b.image1x : scale === 2 ? b.image2x : b.image4x);
}

/** V110-B1 A badge's 1x/2x/4x pictures as a srcset: the screen picks the one that matches size
 *  times density (also per screen, and fractional ones like 150 %), and a missing size is skipped. */
export function badgeSet(b: { image1x: string; image2x: string; image4x: string }): string | undefined {
  // A2-11 A URL with a space or comma would split into more candidates; the plain src does it.
  if ([b.image1x, b.image2x, b.image4x].some((u) => /[\s,]/.test(u ?? ''))) return undefined;
  const parts: string[] = [];
  const seen = new Set<string>();
  for (const [url, d] of [[b.image1x, '1x'], [b.image2x, '2x'], [b.image4x, '4x']] as const) {
    if (!url || seen.has(url)) continue;
    seen.add(url);
    parts.push(`${url} ${d}`);
  }
  // One picture only: no descriptor gain, the plain src does it.
  return parts.length > 1 ? cdnText(parts.join(', ')) : undefined;
}

/** V110-B1 The picture for a badge's hover preview (112 px tall): the largest one there is (the 256 px
 *  one of cyex badges uploaded after that size came, else the 4x). */
export function badgeLarge(b: { image1x: string; image2x: string; image4x: string; imageLarge?: string | null }): string {
  return cdnUrl(b.imageLarge || b.image4x || b.image2x || b.image1x);
}

/** The hover preview picture of a badge: while it is drawn still (reduced motion, paused views) a moving
 *  badge previews with its 256 px still (else its still frame), never the animated large. */
export function badgeTip(
  b: { image1x: string; image2x: string; image4x: string; imageLarge?: string | null; still?: string | null; stillLarge?: string | null },
  still: boolean,
): string {
  return still && b.still ? cdnUrl(b.stillLarge || b.still) : badgeLarge(b);
}

/** Twitch's two `<3` hearts: their 3.0 picture is another drawing (an outlined heart, not the
 *  pixel heart of 1.0 and 2.0), so they stop at 2.0 and look the same on every screen (user). */
const TWITCH_STOP_AT_2 = new Set(['9', '555555584']);

/** Picture URL at a scale: 1, 2 or 4 (3 for providers that stop there). */
function emoteUrl(provider: Provider, id: string, theme: Theme, scale: Scale, f: Motion): string {
  const e = encodeURIComponent(id);
  switch (provider) {
    case 'twitch': {
      // Twitch emotes come in dark and light variants; `static` is the still frame.
      const s = TWITCH_STOP_AT_2.has(id) ? Math.min(scale, 2) : scale === 4 ? 3 : scale;
      return `https://static-cdn.jtvnw.net/emoticons/v2/${e}/${f.still ? 'static' : 'default'}/${theme}/${s}.0`;
    }
    case 'seventv':
      // V116-16 From the host picked in settings.
      return cdnUrl(sevenTvEmote(id, `${scale}x${f.animated && f.still ? '_static' : ''}.webp`));
    case 'bttv':
      return `https://cdn.betterttv.net/emote/${e}/${f.animated && f.still ? 'static/' : ''}${scale === 4 ? 3 : scale}x.webp`;
    case 'cyextv': {
      // V112-01 The id is `<emote>.<picture folder>`; animated emotes have 1x, 2x and 4x, and `_static` stills.
      const key = encodeURIComponent(id.slice(id.indexOf('.') + 1));
      return `https://cdn.cyex.tv/emotes/${key}/${scale}x${f.animated && f.still ? '_static' : ''}.webp`;
    }
    case 'ffz':
      return `https://cdn.frankerfacez.com/emote/${e}/${f.animated && !f.still ? 'animated/' : ''}${scale}`;
  }
}

export function emoteImg(provider: Provider, id: string, theme: Theme, f: Frames): Img {
  const copy = saved(`emote:${provider}:${id}`);
  if (copy) return { src: copy };
  return { src: emoteUrl(provider, id, theme, f.scale, f) };
}

/** The biggest picture, for hover previews (E6) and emote cards (1.41). */
export function emoteLarge(provider: Provider, id: string, theme: Theme, f: Motion = {}): string {
  return saved(`emote:${provider}:${id}`) ?? emoteUrl(provider, id, theme, 4, f);
}

/** The tier a cheer of `bits` shows as: the highest one it reaches. */
export function cheerTier(c: Cheermote, bits: number): CheerTier | undefined {
  let best: CheerTier | undefined;
  for (const t of c.tiers) if (t.bits <= bits && (!best || t.bits > best.bits)) best = t;
  return best ?? c.tiers[0];
}

export function cheerImg(c: Cheermote, tier: CheerTier, theme: Theme, scale: Scale): Img {
  const url = (scale: string) =>
    c.template
      .replace('PREFIX', c.prefix.toLowerCase())
      .replace('BACKGROUND', theme)
      .replace('ANIMATION', 'animated')
      .replace('TIER', String(tier.bits))
      .replace('SCALE', scale)
      .replace('EXTENSION', 'gif');
  return { src: url(String(scale)) };
}
