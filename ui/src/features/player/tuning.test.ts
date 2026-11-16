import assert from 'node:assert/strict';
import { test } from 'node:test';

import { liveConfig, rangeEnd } from './liveEdge.ts';
import { RATE_FAST, RATE_SLOW, SPARE_LOW, Steer } from './steer.ts';
import { LINUX_TUNING, tune, WINDOWS_TUNING } from './tuning.ts';
import { platform } from '../../lib/platform.ts';

const range = (...p: [number, number][]) => ({ length: p.length, start: (i: number) => p[i][0], end: (i: number) => p[i][1] });

test('L21 Windows keeps the measured numbers', () => {
  assert.equal(tune(), WINDOWS_TUNING);
  assert.equal(WINDOWS_TUNING.rateFast, RATE_FAST);
  assert.equal(WINDOWS_TUNING.rateSlow, RATE_SLOW);
  assert.equal(WINDOWS_TUNING.spareExtra, 0);
  assert.equal(WINDOWS_TUNING.canplayMs, 1500);
  assert.equal(WINDOWS_TUNING.rangeTolerance, 0);
});

test('L21 Linux is safer: more spare, gentler catch-up, longer canplay wait', () => {
  assert.equal(tune('linux'), LINUX_TUNING);
  assert.ok(SPARE_LOW + LINUX_TUNING.spareExtra >= 0.75);
  assert.equal(LINUX_TUNING.rateFast, 1.03);
  assert.equal(LINUX_TUNING.canplayMs, 3000);
  assert.ok(LINUX_TUNING.syncLow > WINDOWS_TUNING.syncLow);
  assert.ok(LINUX_TUNING.chunk > WINDOWS_TUNING.chunk);
});

test('L21 rangeEnd tolerates a range that starts a frame late, on Linux only', () => {
  const r = range([10.1, 20]);
  assert.equal(rangeEnd(r, 10), null);
  assert.equal(rangeEnd(r, 10, LINUX_TUNING.rangeTolerance), 20);
  assert.equal(rangeEnd(r, 9.8, LINUX_TUNING.rangeTolerance), null);
});

test('L21 the system picks the numbers at run time', () => {
  const was = platform.os;
  try {
    platform.os = 'linux';
    assert.equal(tune(), LINUX_TUNING);
    assert.equal(liveConfig(true).liveSyncDuration, LINUX_TUNING.syncLow);
    assert.equal(rangeEnd(range([10.1, 20]), 10), 20);
    const s = new Steer();
    s.step(0, 1.2);
    for (let t = 0.5; t <= 5; t += 0.5) s.step(t, 1.2);
    // 1.2 s spare is under SPARE_FAST + 0.5: no speed-up on Linux.
    assert.equal(s.rate, 1);
  } finally {
    platform.os = was;
  }
  assert.equal(liveConfig(true).liveSyncDuration, 5);
});
