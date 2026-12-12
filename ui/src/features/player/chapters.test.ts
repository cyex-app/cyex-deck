import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { Chapter } from '../../ipc/bindings/Chapter.ts';
import { boundaries, chapterAt, chapterRows } from './chapters.ts';

const ch = (id: string, start: number, over: Partial<Chapter> = {}): Chapter => ({ id, start, length: 0, title: id, detail: '', art: null, ...over });
const list = [ch('a', 0), ch('b', 600), ch('c', 4000)];

test('a second is in the last chapter that started by then', () => {
  assert.equal(chapterAt(list, 0)?.id, 'a');
  assert.equal(chapterAt(list, 599.9)?.id, 'a');
  assert.equal(chapterAt(list, 600)?.id, 'b');
  assert.equal(chapterAt(list, 99999)?.id, 'c');
});

test('before the first chapter, without any, or at a bad time is none', () => {
  assert.equal(chapterAt([ch('x', 30)], 10), null);
  assert.equal(chapterAt([], 10), null);
  assert.equal(chapterAt(list, Number.NaN), null);
  assert.equal(chapterAt(list, -1), null);
});

test('boundaries skip the first start and anything past the end', () => {
  assert.deepEqual(boundaries(list, 5000), [600, 4000]);
  assert.deepEqual(boundaries(list, 1000), [600]);
  assert.deepEqual(boundaries([ch('a', 0)], 1000), []);
});

test('rows carry the clock, the current mark and a seek to the start', () => {
  const seen: number[] = [];
  const rows = chapterRows([ch('a', 0, { art: 'https://x/a.jpg' }), ch('b', 3725, { detail: 'round 2' })], 3800, (t) => seen.push(t));
  assert.deepEqual(rows.map((r) => [r.time, r.text, r.current]), [['0:00', 'a', false], ['1:02:05', 'b · round 2', true]]);
  assert.equal(rows[0].art, 'https://x/a.jpg');
  assert.equal(rows[1].art, undefined);
  rows[1].seek();
  assert.deepEqual(seen, [3725]);
});
