import assert from 'node:assert/strict';
import { test } from 'node:test';

import { emoteImg } from '../chat/urls.ts';
import { emoteTip, providerName, TILE_PX, tileHeight, tileMotion } from './emotes.ts';

test('emote tooltip', () => {
  assert.equal(emoteTip({ name: 'KEKW', provider: 'seventv', uses: 1204 }), 'KEKW · 7TV · 1.204 uses');
  assert.equal(emoteTip({ name: 'Kappa', provider: 'twitch', uses: 1 }), 'Kappa · Twitch · 1 use');
  assert.equal(providerName('other'), 'other');
});

test('V115-ST24 a tile shows the same file chat would: moving when chat moves it, else the still', () => {
  const url = (provider: 'seventv' | 'bttv' | 'ffz' | 'twitch', animated: boolean | null, still: boolean) =>
    emoteImg(provider, 'x', 'dark', { ...tileMotion({ provider, animated }, still), scale: 1 }).src;
  // Chat's own call for the same emote: `{ animated: e.animated, still: focus.still }`.
  const chat = (provider: 'seventv' | 'bttv' | 'ffz' | 'twitch', animated: boolean | undefined, still: boolean) =>
    emoteImg(provider, 'x', 'dark', { animated, still, scale: 1 }).src;
  assert.equal(url('seventv', true, false), chat('seventv', true, false));
  assert.equal(url('seventv', true, false), 'https://cdn.7tv.app/emote/x/1x.webp');
  assert.equal(url('seventv', true, true), chat('seventv', true, true));
  assert.equal(url('ffz', true, false), 'https://cdn.frankerfacez.com/emote/x/animated/1');
  assert.equal(url('bttv', false, false), chat('bttv', false, false));
  // Twitch picks its own file: moving unless chat stands still.
  assert.equal(url('twitch', null, false), chat('twitch', undefined, false));
  assert.match(url('twitch', null, true), /\/static\//);
  // Unknown motion (counted before 0.1.15, not loaded now): the still, never a guess.
  assert.equal(url('seventv', null, false), 'https://cdn.7tv.app/emote/x/1x_static.webp');
  assert.equal(url('ffz', null, false), 'https://cdn.frankerfacez.com/emote/x/1');
});

test('V115-ST24 a tile is as tall as a chat emote, never above its slot', () => {
  assert.equal(tileHeight(28), 28);
  assert.equal(tileHeight(32), 32);
  assert.equal(tileHeight(64), TILE_PX);
});
