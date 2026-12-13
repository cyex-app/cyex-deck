// Run with `npm run test:ui` (Node's built-in test runner, no extra packages).

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { NONE, autoFill, heightFor, itemRange, learn, rowRanks, rowTops, spacers, totalHeight, trackCount, visibleRows } from './windowing.ts';

test('autoFill counts columns like CSS auto-fill (V115-H1)', () => {
  // n columns fit when n*min + (n-1)*gap <= width.
  assert.equal(autoFill(250, 250, 14), 1);
  assert.equal(autoFill(513, 250, 14), 1);
  assert.equal(autoFill(514, 250, 14), 2);
  assert.equal(autoFill(1042, 250, 14), 4);
  assert.equal(autoFill(100, 250, 14), 1, 'narrower than one column: still one');
  assert.equal(autoFill(0, 250, 14), 1);
  assert.equal(autoFill(800, 0, 0), 1, 'no min: one column');
});

test('trackCount reads a resolved grid-template-columns', () => {
  assert.equal(trackCount('250px 250px 250px'), 3);
  assert.equal(trackCount('263.5px'), 1);
  assert.equal(trackCount('[a] 10px [b] 10px'), 2);
  assert.equal(trackCount('none'), 1);
  assert.equal(trackCount(''), 1);
});

test('rowRanks: a row ranks as its highest item', () => {
  const ranks = [0, 3, 1, 0, 0, 2, 1];
  assert.deepEqual([...rowRanks(7, 3, (i) => ranks[i])], [3, 2, 1]);
  assert.deepEqual([...rowRanks(0, 3, () => 1)], []);
  assert.deepEqual([...rowRanks(2, 0, () => 1)], [1, 1], 'zero columns count as one');
});

test('heightFor: measured, else the tallest measured, else the estimate', () => {
  assert.equal(heightFor({}, 2, 240), 240);
  assert.equal(heightFor({ 1: 200, 3: 260 }, 1, 240), 200);
  assert.equal(heightFor({ 1: 200, 3: 260 }, 2, 240), 260);
});

test('rowTops and totalHeight leave no gap after the last row', () => {
  const tops = rowTops([0, 1, 0], (r) => (r ? 50 : 30), 10);
  assert.deepEqual([...tops], [0, 40, 100, 140]);
  assert.equal(totalHeight(tops, 10), 130);
  assert.equal(totalHeight(rowTops([], () => 30, 10), 10), 0);
});

test('visibleRows finds the rows that reach into the window', () => {
  // 100 rows of 30 px with a 10 px gap: row r spans [40r, 40r + 30).
  const tops = rowTops(new Int32Array(100), () => 30, 10);
  assert.deepEqual(visibleRows(tops, 10, 0, 100), { first: 0, last: 2 });
  // Row 0 ends at 30: a window starting there begins with row 1.
  assert.deepEqual(visibleRows(tops, 10, 30, 41), { first: 1, last: 1 });
  assert.deepEqual(visibleRows(tops, 10, 29, 40), { first: 0, last: 0 });
  assert.deepEqual(visibleRows(tops, 10, -500, -10), NONE, 'list below the window');
  assert.deepEqual(visibleRows(tops, 10, 5000, 6000), NONE, 'list above the window');
  assert.deepEqual(visibleRows(tops, 10, -500, 5000), { first: 0, last: 99 });
  assert.deepEqual(visibleRows(rowTops([], () => 30, 10), 10, 0, 100), NONE);
  assert.deepEqual(visibleRows(tops, 10, 100, 100), NONE, 'an empty window');
});

test('spacers keep the full height whatever is built', () => {
  const tops = rowTops([0, 1, 0, 0], (r) => (r ? 50 : 30), 10);
  const total = totalHeight(tops, 10);
  for (const span of [
    { first: 0, last: 3 },
    { first: 1, last: 2 },
    { first: 3, last: 3 },
  ]) {
    const { above, below } = spacers(tops, 10, span);
    const built = tops[span.last + 1] - 10 - tops[span.first];
    assert.equal(above + built + below, total, JSON.stringify(span));
  }
  assert.deepEqual(spacers(tops, 10, NONE), { above: total, below: 0 });
});

test('itemRange turns rows into item indexes, the last row short', () => {
  assert.deepEqual(itemRange({ first: 2, last: 4 }, 3, 100), [6, 15]);
  assert.deepEqual(itemRange({ first: 2, last: 4 }, 3, 13), [6, 13]);
  assert.deepEqual(itemRange(NONE, 3, 13), [0, 0]);
});

test('learn adds new ranks, and starts over when a known one changes (width, zoom, font)', () => {
  const known = { 0: 200, 3: 246 };
  assert.equal(learn(known, { 3: 246 }), known, 'nothing new: the same object');
  assert.equal(learn(known, { 3: 246.3 }), known, 'sub-pixel noise is no change');
  assert.deepEqual(learn(known, { 1: 220 }), { 0: 200, 1: 220, 3: 246 });
  assert.deepEqual(learn(known, { 3: 300, 1: 270 }), { 3: 300, 1: 270 }, 'a resize drops what was not measured again');
  assert.equal(learn(known, {}), known);
});
