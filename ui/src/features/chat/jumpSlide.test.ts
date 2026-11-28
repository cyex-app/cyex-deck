import assert from 'node:assert/strict';
import { test } from 'node:test';

import { easeOut, SLIDE_MAX_MS, SLIDE_MIN_MS, slideMs, stepShare } from './jumpSlide.ts';

test('a jump has a length that grows with the distance, within the cap (V113-03)', () => {
  assert.equal(slideMs(100, false), SLIDE_MIN_MS + 5);
  assert.ok(slideMs(1000, false) > slideMs(100, false));
  assert.equal(slideMs(1e7, false), SLIDE_MAX_MS);
  assert.equal(slideMs(-1e7, false), SLIDE_MAX_MS);
});

test('Reduce motion, or nothing to scroll, jumps at once', () => {
  assert.equal(slideMs(5000, true), 0);
  assert.equal(slideMs(0, false), 0);
  assert.equal(slideMs(Number.NaN, false), 0);
});

test('the ease runs from 0 to 1, fast first', () => {
  assert.equal(easeOut(0), 0);
  assert.equal(easeOut(1), 1);
  assert.ok(easeOut(0.5) > 0.5);
  assert.equal(easeOut(2), 1);
});

test('the frame shares add up to the whole distance', () => {
  let left = 1;
  let prev = 0;
  for (const p of [0.25, 0.5, 0.75, 1]) {
    left *= 1 - stepShare(prev, p);
    prev = p;
  }
  assert.ok(Math.abs(left) < 1e-9);
  assert.equal(stepShare(1, 1), 1);
});
