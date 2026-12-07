import assert from 'node:assert/strict';
import { test } from 'node:test';

import { emoteDrawPx, emoteFileScale } from './emoteFile.ts';

test('V113-25 at 100 % the screen picks the file, as before', () => {
  for (const font of [11, 13, 14, 15]) {
    assert.deepEqual(
      [1, 1.25, 1.5, 2, 2.5].map((d) => emoteFileScale(d, font, 1)),
      [1, 2, 2, 2, 4],
    );
  }
});

test('V113-25 bigger emotes load a sharper file', () => {
  // 13 px text: 28 px at 100 %, 56 at 200 %, 84 at 300 %.
  assert.equal(Math.round(emoteDrawPx(13, 2)), 56);
  assert.equal(emoteFileScale(1, 13, 1.25), 2);
  assert.equal(emoteFileScale(1, 13, 2), 2);
  assert.equal(emoteFileScale(1, 13, 3), 4);
  assert.equal(emoteFileScale(1.5, 13, 2), 4);
  assert.equal(emoteFileScale(2, 13, 1.5), 4);
  // Big text at 100 % counts too.
  assert.equal(emoteFileScale(1, 24, 1), 2);
});

test('V113-25 smaller emotes never drop under the screen pick', () => {
  assert.equal(emoteFileScale(1, 13, 0.5), 1);
  assert.equal(emoteFileScale(2, 13, 0.5), 2);
  assert.equal(emoteFileScale(0, 13, 1), 1);
});
