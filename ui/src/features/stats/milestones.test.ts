import assert from 'node:assert/strict';
import { test } from 'node:test';

import { progress, progressText } from './milestones.ts';

test('progress texts per unit', () => {
  assert.equal(progressText({ id: 'a', title: '', have: 87 * 3600 + 20 * 60, need: 100 * 3600, unit: 'secs' }), '87h 20m of 100h');
  assert.equal(progressText({ id: 'b', title: '', have: 5, need: 7, unit: 'days' }), '5 of 7 days');
  assert.equal(progressText({ id: 'c', title: '', have: 870, need: 1000, unit: 'messages' }), '870 of 1.000 messages');
});

test('progress is clamped', () => {
  assert.equal(progress({ id: 'a', title: '', have: 50, need: 100, unit: 'secs' }), 50);
  assert.equal(progress({ id: 'a', title: '', have: 150, need: 100, unit: 'secs' }), 100);
  assert.equal(progress({ id: 'a', title: '', have: 5, need: 0, unit: 'secs' }), 0);
});
