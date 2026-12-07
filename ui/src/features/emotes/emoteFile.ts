// V113-27 How tall a full chat emote draws and which file it loads. At 100 % every emote is its
// file's own 1x size in CSS px: 7TV, FFZ and cyex.tv 32 px, Twitch and BTTV 28 (user); with
// "Same height for all emotes" Twitch and BTTV draw 32 too. Only the emote size scales it, not
// the text size (V113-28).
// V113-25 The file follows the drawn size times the screen's density, as Chatterino picks by
// emote scale times UI scale: within a little of the 1x file, the screen's own pick stays (V105-08).

import type { Provider } from '../../ipc/bindings/Provider';
import { pictureScale, type Scale } from '../../lib/scale.ts';

/** A 1x file's full height, px. */
const FILE_1X: Record<Provider, number> = { twitch: 28, seventv: 32, bttv: 28, ffz: 32, cyextv: 32 };
/** Drawn up to this much over the 1x file, the screen's own pick holds. */
const SLACK = 1.05;

/** A full emote's height at 100 %, px: its 1x file's, or 32 for all with `same`. */
export function fullPx(provider: Provider, same: boolean): number {
  return same ? 32 : FILE_1X[provider];
}

/** Drawn height of a full emote at `emoteScale` (1 = 100 %), CSS px. */
export function emoteDrawPx(provider: Provider, emoteScale: number, same: boolean): number {
  return fullPx(provider, same) * emoteScale;
}

/** The file scale for a `provider` picture drawn `drawPx` tall. */
export function emoteFileScale(dpr: number, provider: Provider, drawPx: number): Scale {
  const over = drawPx / FILE_1X[provider];
  return pictureScale((dpr || 1) * (over > SLACK ? over : 1));
}
