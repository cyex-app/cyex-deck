import assert from 'node:assert/strict';
import { test } from 'node:test';

import { addedList, canAdd, tooMany } from './addSeveral.ts';

const [a, b] = [{ id: 'a' }, { id: 'b' }];

test('the one in the field counts, each channel once', () => {
  assert.deepEqual(addedList([], null), []);
  assert.deepEqual(addedList([], a), [a]);
  assert.deepEqual(addedList([a], b), [a, b]);
  assert.deepEqual(addedList([a, b], { id: 'a' }), [a, b]);
});

test('the limit counts new channels only and never holds back a single one', () => {
  assert.equal(tooMany(6, 3, 0), '');
  assert.equal(tooMany(6, 4, 1), '');
  assert.equal(tooMany(6, 4, 0), 'A tab holds 9 channels. Room for 3 more.');
  assert.equal(tooMany(11, 2, 0), 'A tab holds 9 channels. Room for 0 more.');
  assert.equal(tooMany(9, 1, 0), '');
});

test('V118-90 a typed name that is no channel yet holds the others back', () => {
  assert.equal(canAdd(0, 0, '', '', false), false);
  assert.equal(canAdd(2, 0, '', '', false), true);
  assert.equal(canAdd(1, 0, '', 'secon', false), false);
  assert.equal(canAdd(2, 0, '', 'second', true), true);
  assert.equal(canAdd(2, 2, '', '', false), false);
  assert.equal(canAdd(3, 0, 'Room for 1 more.', '', false), false);
});
