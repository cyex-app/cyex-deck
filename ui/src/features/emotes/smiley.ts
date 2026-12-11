// V110-N18 Twitch's smileys (:) :/ <3 and the robot, monkey and purple sets) come as small
// pictures (about 18 px tall at 1.0 against 28 for an emote). Drawn at emote height they look
// blown up, so chat draws them a bit smaller (user, 2026/11/13). Told apart by the picture's size.

import { CappedMap } from '../../lib/capped.ts';

/** Twitch emote ids seen to be small this session, with their 1x height in px (V113-27), so a
 *  line drawn again starts at the right size. */
export const smileys = new CappedMap<string, number>(2000);

/** Pixel height of a full-size Twitch emote at each CDN scale (`…/1.0`, `/2.0`, `/3.0`). */
const FULL: Record<string, number> = { '1': 28, '2': 56, '3': 112 };
/** How many times the 1x picture a smiley's CDN scale is: its 3.0 is 3x (54 for 18, measured
 *  2026/12/07), though a new emote's 3.0 is 4x (112 for 28). */
const TIMES: Record<string, number> = { '1': 1, '2': 2, '3': 3 };
/** Under this share of a full emote a picture is a smiley. V113-27 At 3.0 old emotes like Kappa are
 *  3x (84 of 112), smileys 54: 0.8 took Kappa for a smiley once 300 % loaded 3.0. */
const SHARE: Record<string, number> = { '1': 0.8, '2': 0.8, '3': 0.7 };

/** A Twitch picture clearly shorter than a full emote at its scale is a smiley. */
export function isSmiley(src: string, naturalHeight: number): boolean {
  const m = /static-cdn\.jtvnw\.net\/emoticons\/v2\/[^/]+\/[^/]+\/[^/]+\/([123])\.0$/.exec(src);
  if (!m || naturalHeight <= 0) return false;
  return naturalHeight < FULL[m[1]] * SHARE[m[1]];
}

/** V113-27 A smiley's 1x height from its picture: the loaded height over its CDN scale. */
export function smiley1x(src: string, naturalHeight: number): number | null {
  const m = /static-cdn\.jtvnw\.net\/emoticons\/v2\/.+\/([123])\.0$/.exec(src);
  return m && naturalHeight > 0 ? naturalHeight / TIMES[m[1]] : null;
}
