import assert from 'node:assert/strict';
import { test } from 'node:test';

import { clipSub } from './clipSub.ts';

test('V114-24 a channel clip line has the clipper and the date', () => {
  assert.equal(clipSub({ channelName: 'Bob', clippedBy: 'Cy' }, '2026/12/01', false), 'by Cy · 2026/12/01');
  assert.equal(clipSub({ channelName: 'Bob', clippedBy: null }, '2026/12/01', false), '2026/12/01');
});

test('V114-24 a category clip line names the channel first', () => {
  assert.equal(clipSub({ channelName: 'Bob', clippedBy: 'Cy' }, '2026/12/01', true), 'Bob · by Cy · 2026/12/01');
  assert.equal(clipSub({ channelName: '', clippedBy: null }, '2026/12/01', true), '2026/12/01');
});
