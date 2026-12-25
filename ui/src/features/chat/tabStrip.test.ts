import assert from 'node:assert/strict';
import { test } from 'node:test';

import { stripSteps, wrap } from './tabStrip.ts';

const shown = (index: number, count: number) => stripSteps(count).map((s) => wrap(index, s, count));

test('V118-92 the pick sits in the middle, the next Tab to its right', () => {
  assert.deepEqual(shown(4, 10), [2, 3, 4, 5, 6]);
});

test('V118-92 it goes round without an end', () => {
  assert.deepEqual(shown(0, 10), [8, 9, 0, 1, 2]);
  assert.deepEqual(shown(9, 10), [7, 8, 9, 0, 1]);
  let i = 0;
  for (let n = 0; n < 25; n++) i = wrap(i, 1, 10);
  assert.equal(i, 5);
  assert.equal(wrap(0, -1, 10), 9);
});

test('V118-92 few matches show once each', () => {
  assert.deepEqual(shown(0, 1), [0]);
  assert.deepEqual(shown(0, 2), [0, 1]);
  assert.deepEqual(shown(1, 2), [1, 0]);
  assert.deepEqual(shown(0, 3), [2, 0, 1]);
  assert.deepEqual(shown(3, 4), [2, 3, 0, 1]);
  assert.deepEqual(stripSteps(0), []);
});
