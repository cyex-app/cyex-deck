import assert from 'node:assert/strict';
import { test } from 'node:test';

import { barSteps, stepsFor } from './barSteps.ts';

test('V118-P6 a step of a bar is at most half a device pixel, also once the bar is twice as wide', () => {
  for (const [px, dpr, ms] of [[340, 1, 20 * 60_000], [640, 1.5, 20 * 60_000], [2_560, 1.5, 300_000], [340, 2, 60_000]]) {
    const n = stepsFor(px, dpr, ms);
    assert.ok((2 * px * dpr) / n <= 0.5, `${px} px`);
    assert.ok(n / (ms / 1000) <= 60);
  }
  assert.equal(stepsFor(640, 1.5, 1_200_000) / 1_200, 3.2, 'a pin of 20 min moves about 3 times a second');
});

test('V118-P6 a short bar moves 60 times a second at most, and always at least once', () => {
  assert.equal(stepsFor(1_000, 2, 5_000), 300);
  assert.equal(stepsFor(0, 1, 0), 1);
  assert.equal(stepsFor(NaN, 1, 5_000), 1);
});

test('V118-P6 a bar nobody has laid out yet counts as wide as the window', () => {
  const g = globalThis as { innerWidth?: number; devicePixelRatio?: number };
  const was = [g.innerWidth, g.devicePixelRatio];
  [g.innerWidth, g.devicePixelRatio] = [1_000, 1];
  try {
    assert.equal(barSteps({ offsetWidth: 0 } as HTMLElement, 1_000_000), 'steps(4000)');
    assert.equal(barSteps({ offsetWidth: 300 } as HTMLElement, 1_000_000), 'steps(1200)');
  } finally {
    [g.innerWidth, g.devicePixelRatio] = was;
  }
});
