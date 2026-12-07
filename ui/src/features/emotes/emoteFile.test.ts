import assert from 'node:assert/strict';
import { test } from 'node:test';

import { emoteDrawPx, emoteFileScale, fullPx } from './emoteFile.ts';

test('V113-27 1x pixel sizes: 32, Twitch and BTTV 28; same height makes all 32', () => {
  assert.deepEqual((['seventv', 'ffz', 'cyextv', 'twitch', 'bttv'] as const).map((p) => fullPx(p, false)), [32, 32, 32, 28, 28]);
  assert.deepEqual((['seventv', 'twitch', 'bttv'] as const).map((p) => fullPx(p, true)), [32, 32, 32]);
  assert.equal(emoteDrawPx('seventv', 1, false), 32);
  assert.equal(emoteDrawPx('bttv', 3, false), 84);
  assert.equal(emoteDrawPx('twitch', 0.75, false), 21);
});

test('V113-25 at 100 % the screen picks the file', () => {
  for (const p of ['seventv', 'ffz', 'cyextv', 'bttv', 'twitch'] as const) {
    assert.deepEqual(
      [1, 1.25, 1.5, 2, 2.5].map((d) => emoteFileScale(d, p, emoteDrawPx(p, 1, false))),
      [1, 2, 2, 2, 4],
    );
  }
});

test('V113-27 a picture drawn over its 1x file loads a sharper one', () => {
  // Twitch and BTTV drawn 32 with the same height.
  assert.equal(emoteFileScale(1, 'twitch', emoteDrawPx('twitch', 1, true)), 2);
  assert.equal(emoteFileScale(1, 'bttv', emoteDrawPx('bttv', 1, true)), 2);
  assert.equal(emoteFileScale(1, 'seventv', emoteDrawPx('seventv', 1, true)), 1);
  assert.equal(emoteFileScale(1, 'seventv', emoteDrawPx('seventv', 2, false)), 2);
  assert.equal(emoteFileScale(1, 'seventv', emoteDrawPx('seventv', 3, false)), 4);
  assert.equal(emoteFileScale(1.5, 'bttv', emoteDrawPx('bttv', 2, false)), 4);
  assert.equal(emoteFileScale(1, 'ffz', 112), 4);
});

test('V113-25 smaller emotes never drop under the screen pick', () => {
  assert.equal(emoteFileScale(1, 'seventv', emoteDrawPx('seventv', 0.5, false)), 1);
  assert.equal(emoteFileScale(2, 'bttv', 14), 2);
  assert.equal(emoteFileScale(0, 'ffz', 32), 1);
});
