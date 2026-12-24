import assert from 'node:assert/strict';
import { test } from 'node:test';

import { fits, MAX_PICKED, roomText, toggled } from './picks.ts';

const c = (n: number) => ({ id: String(n) });

test('a channel is picked once and comes out again, the rest keep their order', () => {
  let list = toggled([], c(1))!;
  list = toggled(list, c(2))!;
  list = toggled(list, c(3))!;
  assert.deepEqual(list, [c(1), c(2), c(3)]);
  assert.deepEqual(toggled(list, c(2)), [c(1), c(3)]);
  assert.deepEqual(toggled(toggled(list, c(2))!, c(2)), [c(1), c(3), c(2)]);
});

test('nine at most; a full list still lets one go', () => {
  const full = Array.from({ length: MAX_PICKED }, (_, i) => c(i));
  assert.equal(MAX_PICKED, 9);
  assert.equal(toggled(full, c(99)), null);
  assert.equal(toggled(full, c(0))!.length, 8);
});

test('an open tab takes what is left of nine', () => {
  assert.equal(fits(7, 2), true);
  assert.equal(fits(7, 3), false);
  assert.equal(fits(12, 0), false);
  assert.equal(roomText(7), 'Room for 2 more.');
  assert.equal(roomText(9), 'It is full.');
  assert.equal(roomText(12), 'It is full.');
});
