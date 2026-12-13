// V115-ST11 The emote grid's texts.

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
