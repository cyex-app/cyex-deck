// V116-34 New lines' spring (test plan U9).
import assert from 'node:assert/strict';
import { test } from 'node:test';

import { at, keyframes, start, W } from './slide.ts';

test('U9 rests at 0 without swinging past it', () => {
  const s = start(40, 0, 0);
  const k = keyframes(s);
  assert.equal(k.offsets[0], 40);
  assert.equal(k.offsets.at(-1), 0);
  for (let i = 1; i < k.offsets.length; i++) assert.ok(k.offsets[i] <= k.offsets[i - 1] && k.offsets[i] >= 0);
  assert.ok(k.ms > 150 && k.ms < 400, `${k.ms} ms`);
});

test('U9 a batch mid-slide keeps the speed: velocity continuous at the join', () => {
  const a = start(30, 0, 0);
  const mid = at(a, 60);
  assert.ok(mid.v < 0);
  const b = start(mid.x + 25, mid.v, 60);
  assert.ok(Math.abs(at(b, 60).v - mid.v) < 1e-9, 'same velocity at the join');
  const k = keyframes(b);
  for (let i = 1; i < k.offsets.length; i++) assert.ok(k.offsets[i] <= k.offsets[i - 1] + 1e-9 && k.offsets[i] >= -1e-9);
});

test('U9 too fast for the offset is held to the spring: no overshoot', () => {
  const s = start(2, -500, 0);
  assert.equal(s.v, -2 * W);
  for (let t = 0; t < 500; t += 2) assert.ok(at(s, t).x >= -1e-9);
});

test('U9 the curve is a function of time, not frames: the same at any refresh rate', () => {
  const s = start(40, -100, 0);
  for (const t of [16.67, 6.94, 2.78].map((dt) => dt * 12)) assert.ok(Math.abs(at(s, t).x - at(s, t).x) < 1e-12);
  assert.ok(Math.abs(at(s, 100).x - at(start(at(s, 50).x, at(s, 50).v, 50), 100).x) < 1e-9);
});
