import assert from 'node:assert/strict';
import { test } from 'node:test';

import { GAP_MS, StepGate } from './steps.ts';

test('V118-26 a step goes at once, then at most one per kind and gap, with how many were left out', () => {
  const g = new StepGate();
  assert.equal(g.take('batch', 1000), 0);
  assert.equal(g.take('glide', 1000), 0, 'another kind goes too');
  assert.equal(g.take('batch', 1050), null);
  assert.equal(g.take('batch', 1000 + GAP_MS - 1), null);
  assert.equal(g.take('batch', 1000 + GAP_MS), 2);
  assert.equal(g.take('batch', 5000), 0);
});
