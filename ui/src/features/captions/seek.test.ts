import assert from 'node:assert/strict';
import { test } from 'node:test';

import { CATCH_UP_MAX, frameStart, isCatchUp, type Place } from './seek.ts';

// G1 (pass 4): a small forward catch-up seek keeps the generation; anything else is a new one.
test('G1 catch-up seeks keep the session, real jumps do not', () => {
  const at = (time: number, wall: number, rate = 1): Place => ({ time, at: wall, rate });
  // Played 2 s since the last reading at 1x: play would be at 102.
  assert.ok(isCatchUp(at(100, 50), 102.5, 52), 'edge jump of 0.5 s');
  assert.ok(isCatchUp(at(100, 50), 102 + CATCH_UP_MAX, 52), 'up to the limit');
  assert.ok(!isCatchUp(at(100, 50), 102 + CATCH_UP_MAX + 0.01, 52), 'further: a real jump');
  assert.ok(!isCatchUp(at(100, 50), 101, 52), 'backward: replays audio');
  assert.ok(isCatchUp(at(100, 50), 101.9, 52), 'jitter of a tenth is not a seek back');
  // Rate-aware: at 1.1x for 10 s play is at 111, so a seek to 112 is a 1 s catch-up...
  assert.ok(isCatchUp(at(100, 0, 1.1), 112, 10));
  // ...and at 1x the same target would be 2 s ahead: still a catch-up; at 0.9x 3 s: also.
  assert.ok(isCatchUp(at(100, 0, 0.9), 112, 10));
  assert.ok(!isCatchUp(at(100, 0, 0.9), 113.1, 10));
  // No reading yet: never a catch-up.
  assert.ok(!isCatchUp(null, 1, 1));
});

// T1 (pass 4): a frame's start in media time respects the playback rate.
test('T1 frame stamps follow the playback rate', () => {
  for (const rate of [1, 1.05, 2]) {
    // The frame (2.400 samples = 0.15 s of wall time) ended 0.2 s ago on the context clock;
    // the video now shows 500. In media time it started 0.2*rate + 0.15*rate before that.
    const start = frameStart(500, 10.2, 10, 2_400, rate);
    const truth = 500 - 0.2 * rate - 0.15 * rate;
    assert.ok(Math.abs(start - truth) < 0.001, `rate ${rate}: ${start} vs ${truth}`);
  }
  // A frame that "ends in the future" (clock skew) is treated as ending now.
  assert.equal(frameStart(10, 1, 2, 1_600, 1), 10 - 0.1);
});
