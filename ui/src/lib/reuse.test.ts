// Run with `npm run test:ui` (Node's built-in test runner, no extra packages).

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { reuseList, reuseMap, same } from './reuse.ts';

const card = (id: string, viewers: number | null, tags: string[] = []) => ({
  id,
  login: id,
  avatar: null,
  stream: viewers === null ? null : { viewers, game: { id: '1', name: 'Chess' }, tags },
});

test('same compares plain data deeply (V115-H3)', () => {
  assert.ok(same(card('a', 5, ['x']), card('a', 5, ['x'])));
  assert.ok(!same(card('a', 5, ['x']), card('a', 6, ['x'])));
  assert.ok(!same(card('a', 5, ['x']), card('a', 5, ['x', 'x'])));
  assert.ok(!same(card('a', 5), card('a', null)));
  assert.ok(!same({ a: 1 }, { a: 1, b: undefined }), 'a key more is a change');
  assert.ok(!same({ a: 1, b: undefined }, { a: 1, c: undefined }));
  assert.ok(!same([1], { 0: 1 }));
  assert.ok(same(null, null));
  assert.ok(!same(null, {}));
});

test('reuseList keeps the old objects of unchanged items, and the old list when nothing changed', () => {
  const prev = [card('a', 5), card('b', 7), card('c', null)];
  const same3 = reuseList(prev, [card('a', 5), card('b', 7), card('c', null)], (c) => c.id);
  assert.equal(same3, prev, 'nothing changed: the very same list');

  const next = reuseList(prev, [card('a', 5), card('b', 8), card('c', null)], (c) => c.id);
  assert.notEqual(next, prev);
  assert.equal(next[0], prev[0]);
  assert.notEqual(next[1], prev[1]);
  assert.equal(next[1].stream?.viewers, 8);
  assert.equal(next[2], prev[2]);

  const moved = reuseList(prev, [card('b', 7), card('a', 5), card('c', null)], (c) => c.id);
  assert.notEqual(moved, prev, 'a new order is a new list');
  assert.equal(moved[0], prev[1]);
  assert.equal(moved[1], prev[0]);

  const shorter = reuseList(prev, [card('a', 5), card('b', 7)], (c) => c.id);
  assert.deepEqual(shorter.map((c) => c.id), ['a', 'b']);
  assert.notEqual(shorter, prev);

  const fresh = [card('a', 1)];
  assert.equal(reuseList(null, fresh, (c) => c.id), fresh);
  assert.equal(reuseList([], fresh, (c) => c.id), fresh);
});

test('reuseMap keeps the old map when keys and values are equal', () => {
  const prev = new Map([['a', { start: 's', title: 't' }]]);
  assert.equal(reuseMap(prev, new Map([['a', { start: 's', title: 't' }]])), prev);
  const changed = new Map([['a', { start: 's2', title: 't' }]]);
  assert.equal(reuseMap(prev, changed), changed);
  const other = new Map([['b', { start: 's', title: 't' }]]);
  assert.equal(reuseMap(prev, other), other);
  const empty = new Map();
  assert.equal(reuseMap(new Map(), empty).size, 0);
});
