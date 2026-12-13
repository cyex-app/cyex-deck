import assert from 'node:assert/strict';
import { test } from 'node:test';

import { setAppClock } from '../../lib/format.ts';
import { CELLS, cellTip, COLS, firstCell, heatSteps, moveCell } from './heat.ts';

test('empty range: every cell at step 0', () => {
  assert.deepEqual(new Set(heatSteps([])), new Set([0]));
  assert.equal(heatSteps([]).length, CELLS);
  assert.deepEqual(new Set(heatSteps(Array(CELLS).fill(0))), new Set([0]));
});

test('steps: zero stays 0, the rest split in quartiles, the top is 4', () => {
  const v = Array(CELLS).fill(0);
  [10, 20, 30, 40, 50, 60, 70, 80].forEach((x, i) => (v[i] = x));
  const s = heatSteps(v);
  assert.deepEqual(s.slice(0, 8), [1, 1, 2, 2, 3, 3, 4, 4]);
  assert.equal(s[8], 0);
});

test('one lit cell is the top step', () => {
  const v = Array(CELLS).fill(0);
  v[5] = 3;
  assert.equal(heatSteps(v)[5], 4);
  assert.equal(heatSteps(v)[6], 0);
});

test('tooltip text', () => {
  setAppClock('h24');
  assert.equal(cellTip(COLS + 21, 12000), 'Tuesday 21:00 to 22:00 · 3h 20m');
  assert.equal(cellTip(6 * COLS + 23, 60), 'Sunday 23:00 to 00:00 · 1m');
});

test('arrow keys stay inside the grid', () => {
  assert.equal(moveCell(0, 'ArrowLeft'), 0);
  assert.equal(moveCell(0, 'ArrowUp'), 0);
  assert.equal(moveCell(0, 'ArrowRight'), 1);
  assert.equal(moveCell(0, 'ArrowDown'), COLS);
  assert.equal(moveCell(CELLS - 1, 'ArrowRight'), CELLS - 1);
  assert.equal(moveCell(CELLS - 1, 'ArrowDown'), CELLS - 1);
  assert.equal(moveCell(COLS + 5, 'Home'), COLS);
  assert.equal(moveCell(COLS + 5, 'End'), 2 * COLS - 1);
  assert.equal(moveCell(COLS + 5, 'End', true), CELLS - 1);
  assert.equal(moveCell(COLS + 5, 'Home', true), 0);
  assert.equal(moveCell(3, 'a'), null);
});

test('focus starts on the busiest cell', () => {
  const v = Array(CELLS).fill(0);
  v[40] = 9;
  assert.equal(firstCell(v), 40);
  assert.equal(firstCell([]), 0);
});
