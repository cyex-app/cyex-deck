import assert from 'node:assert/strict';
import { test } from 'node:test';

import { ReadMentions, without } from './readMentions.ts';

test('V118-95 seen in one list, a line leaves the other count', () => {
  const r = new ReadMentions();
  let other: readonly string[] = ['c/1', 'c/2', 'd/9'];
  r.onRead((keys) => (other = without(other, keys)));
  r.read(['c/1', 'x/5']);
  assert.deepEqual(other, ['c/2', 'd/9']);
  r.read(['c/2', 'd/9']);
  assert.deepEqual(other, [], 'the count is gone');
});

test('V118-95 the copy that comes after the line was seen is no news', () => {
  const r = new ReadMentions();
  r.read(['c/1']);
  assert.deepEqual(r.fresh(['c/1', 'c/2']), ['c/2']);
});

test('V118-95 nothing read changes nothing', () => {
  const counted = ['c/1'];
  assert.equal(without(counted, new Set(['c/2'])), counted, 'the same array');
  const r = new ReadMentions();
  let calls = 0;
  r.onRead(() => calls++);
  r.read([]);
  assert.equal(calls, 0);
});

test('V118-95 it remembers a limited number, the newest', () => {
  const r = new ReadMentions();
  r.read(Array.from({ length: 3_000 }, (_, i) => `c/${i}`));
  assert.deepEqual(r.fresh(['c/0', 'c/999', 'c/1000', 'c/2999']), ['c/0', 'c/999']);
});
