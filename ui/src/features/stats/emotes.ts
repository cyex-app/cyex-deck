// V115-ST11 The emote grid's texts. V115-ST24 Which picture a tile shows.

import { plural } from './format.ts';

const PROVIDERS: Record<string, string> = {
  twitch: 'Twitch',
  seventv: '7TV',
  bttv: 'BTTV',
  ffz: 'FFZ',
  cyextv: 'cyex.tv',
};

export const providerName = (p: string): string => PROVIDERS[p] ?? p;

/** "KEKW · 7TV · 1.204 uses". */
export function emoteTip(e: { name: string; provider: string; uses: number }): string {
  return `${e.name} · ${providerName(e.provider)} · ${plural(e.uses, 'use')}`;
}

/** V115-ST24 How a tile's picture moves, so its file is the one chat shows for that emote
 *  (`urls.ts` emoteUrl): Twitch picks its own file (moving when it has one) unless still;
 *  others move only when known to (`animated`); unknown ones (counted before 0.1.15 and not in
 *  the emote data loaded now) show their still. `still`: chat's own rule (`focus.still`). */
export function tileMotion(e: { provider: string; animated: boolean | null }, still: boolean): { animated?: boolean; still: boolean } {
  if (e.provider === 'twitch') return { still };
  if (e.animated === null) return { animated: true, still: true };
  return { animated: e.animated, still };
}

/** V115-ST24 The slot a tile's picture fits in, px. */
export const TILE_PX = 40;

/** V115-ST24 A tile's picture height: a full chat emote's (`drawPx`), never above the slot. */
export const tileHeight = (drawPx: number): number => Math.min(TILE_PX, Math.round(drawPx));
