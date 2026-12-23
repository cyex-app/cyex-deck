import assert from 'node:assert/strict';
import { test } from 'node:test';

import { clampVolume, LIMITER, LIMITER_MAKEUP, maxVolume, needsResume, split, graphGain, mayBuild } from './boost.ts';

test('up to 100 % the element does the work', () => {
  assert.deepEqual(split(0.4), { element: 0.4, gain: 1 });
  assert.deepEqual(split(1), { element: 1, gain: 1 });
});

test('above 100 % the gain takes the rest', () => {
  assert.deepEqual(split(3.2), { element: 1, gain: 3.2 });
});

test('the boost sets the slider range', () => {
  assert.equal(clampVolume(7, true), 5);
  assert.equal(clampVolume(7, false), 1);
  assert.equal(clampVolume(-1, true), 0);
  assert.equal(maxVolume(false), 1);
});

test('limiter takes its own make-up gain back out', () => {
  assert.ok(Math.abs(20 * Math.log10(LIMITER_MAKEUP) + 1.71) < 0.005);
  assert.deepEqual(LIMITER, { threshold: -3, knee: 0, ratio: 20, attack: 0.003, release: 0.25 });
});

test('the boost context is resumed unless running or closed', () => {
  assert.equal(needsResume('suspended'), true);
  assert.equal(needsResume('interrupted'), true);
  assert.equal(needsResume('running'), false);
  assert.equal(needsResume('closed'), false);
});

test('V118-23 on Linux the gain does volume and mute, elsewhere the element does', () => {
  assert.equal(graphGain(true, 1, 0.2), 0.2);
  assert.equal(graphGain(true, 3, 1), 3);
  assert.equal(graphGain(true, 3, 0), 0, 'muted');
  assert.equal(graphGain(false, 1, 0.2), 1);
  assert.equal(graphGain(false, 3, 0), 3);
});

test('V118-23 on Linux a player keeps its own sound until the context runs', () => {
  const ctx = (state: string, currentTime: number) => ({ state, currentTime });
  assert.equal(mayBuild(true, false, ctx('suspended', 9)), false);
  assert.equal(mayBuild(true, true, ctx('running', 9)), false, 'paused (L146)');
  assert.equal(mayBuild(true, false, ctx('running', 0)), false, 'no sound out yet');
  assert.equal(mayBuild(true, false, null), false);
  assert.equal(mayBuild(true, false, ctx('running', 9)), true);
  assert.equal(mayBuild(false, true, null), true, 'Windows as before');
});
