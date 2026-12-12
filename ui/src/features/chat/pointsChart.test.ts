import assert from 'node:assert/strict';
import { test } from 'node:test';

import { chartOf, HEIGHT } from './pointsChart.ts';

const DAY = 86_400_000;

test('V114-35 a line needs two points and some time between them', () => {
  assert.equal(chartOf([], 1000, 5), null);
  assert.equal(chartOf([[0, 5]], 1000, 5), null, 'under a minute');
  assert.equal(chartOf([], DAY, null), null);
  assert.ok(chartOf([[0, 5]], DAY, 9));
});

test('V114-35 the line runs from the first sample to now and keeps its range', () => {
  const c = chartOf([[0, 100], [DAY, 300], [2 * DAY, 200]], 3 * DAY, 250);
  assert.ok(c);
  assert.deepEqual([c.lo, c.hi, c.from, c.to], [100, 300, 0, 3 * DAY]);
  assert.equal(c.d.match(/[ML]/g)?.length, 4);
  assert.ok(c.d.startsWith('M3.0,'));
});

test('V114-35 a flat balance is drawn in the middle, and a sample at now is not doubled', () => {
  const c = chartOf([[0, 7], [DAY, 7]], DAY, 7);
  assert.ok(c);
  assert.equal(c.d.match(/[ML]/g)?.length, 2);
  assert.ok(c.d.includes(`,${(HEIGHT / 2).toFixed(1)}`));
});

test('V114-35 broken samples are skipped', () => {
  const c = chartOf([[Number.NaN, 1], [0, 10], [DAY, 20]], 2 * DAY, null);
  assert.ok(c);
  assert.equal(c.lo, 10);
});
