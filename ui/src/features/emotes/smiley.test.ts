import assert from 'node:assert/strict';
import { test } from 'node:test';
import { isSmiley, smiley1x } from './smiley.ts';

const url = (s: number) => `https://static-cdn.jtvnw.net/emoticons/v2/1/default/dark/${s}.0`;

test('V110-N18 small Twitch pictures are smileys, full ones are emotes', () => {
  assert.equal(isSmiley(url(1), 18), true);
  assert.equal(isSmiley(url(2), 36), true);
  assert.equal(isSmiley(url(3), 72), true);
  assert.equal(isSmiley(url(3), 54), true);
  assert.equal(isSmiley(url(1), 28), false);
  assert.equal(isSmiley(url(2), 56), false);
  assert.equal(isSmiley(url(3), 112), false);
  // V113-27 Kappa's 3.0 is 3x (84 px): an emote, not a smiley.
  assert.equal(isSmiley(url(3), 84), false);
  assert.equal(isSmiley('https://cdn.7tv.app/emote/x/1x.webp', 10), false, 'only Twitch');
  assert.equal(isSmiley(url(1), 0), false, 'not loaded');
});

test('V113-27 a smiley draws at its own 1x height', () => {
  const u = (s: number) => `https://static-cdn.jtvnw.net/emoticons/v2/1/default/dark/${s}.0`;
  assert.equal(smiley1x(u(1), 18), 18);
  assert.equal(smiley1x(u(2), 36), 18);
  assert.equal(smiley1x(u(3), 54), 18);
  assert.equal(smiley1x('blob:x', 18), null);
});
