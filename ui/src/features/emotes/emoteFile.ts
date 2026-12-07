// V113-25 Which emote file a chat emote loads, by the size it draws at (emote scale and text
// size) times the screen's density, as Chatterino picks by emote scale times UI scale. A full
// emote draws 2.15em tall (design/emotes.css); a 1x file is 32 px tall (7TV, FFZ, cyex.tv; BTTV
// and Twitch 28), so up to a little over 1x size the screen's own pick stays (V105-08).

import { pictureScale, type Scale } from '../../lib/scale.ts';

/** A full emote's height in text heights (design/emotes.css `.emote`). */
export const EMOTE_EM = 2.15;
/** A full emote's 1x file height, px. */
const FILE_1X = 32;
/** Drawn up to this much over the 1x file, the screen's own pick holds (13 to 15 px text at 100 %). */
const SLACK = 1.05;

/** Drawn height of a full emote, CSS px. */
export function emoteDrawPx(fontPx: number, emoteScale: number): number {
  return fontPx * EMOTE_EM * emoteScale;
}

/** The file scale for a full emote drawn at `fontPx` text and `emoteScale` (1 = 100 %). */
export function emoteFileScale(dpr: number, fontPx: number, emoteScale: number): Scale {
  const over = emoteDrawPx(fontPx, emoteScale) / FILE_1X;
  return pictureScale((dpr || 1) * (over > SLACK ? over : 1));
}
