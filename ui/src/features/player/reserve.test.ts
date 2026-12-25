import assert from 'node:assert/strict';
import { test } from 'node:test';
import { liveConfig, maxLatency } from './liveEdge.ts';
import { GIVE_BACK_MS, Reserve, RESERVE_MAX } from './reserve.ts';
import { Steer } from './steer.ts';

test('V118-103 a usual stream keeps today’s distances', () => {
  const r = new Reserve();
  assert.equal(r.pieces([2, 2, 2, 2]), false);
  r.pieces([2, 2, 4.17, 2]);
  r.stopped(1500, 0);
  assert.equal(r.hold(0), 0);
  assert.equal(liveConfig(true).liveSyncDuration, liveConfig(true, undefined, 0).liveSyncDuration);
  assert.equal(maxLatency(true, false), 12);
});

test('V118-103 long pieces: the two listed ahead don’t count as buffer', () => {
  const r = new Reserve();
  assert.equal(r.pieces([4.17, 4.17, 4.17, 4.17]), true);
  assert.equal(r.pieces([4.17, 0.2, 4.17, 4.17]), false, 'a cut changes nothing');
  assert.ok(Math.abs(r.hold(0) - 4.34) < 0.01);
  const usual = liveConfig(true), held = liveConfig(true, undefined, r.hold(0));
  assert.ok(Math.abs(held.liveSyncDuration! - usual.liveSyncDuration! - 4.34) < 0.01);
  assert.ok(Math.abs(held.liveMaxLatencyDuration! - 16.34) < 0.01);
  assert.ok(held.liveMaxLatencyDuration! > held.liveSyncDuration!, 'hls.js refuses the rest');
  assert.equal(maxLatency(true, true, 4), maxLatency(true, true), 'paused: never pulled');
  assert.equal(r.pieces([20, 20, 20]), true);
  assert.ok(r.hold(0) <= 8);
});

test('V118-103 a long stop is kept in part, up to a most, and given back in calm', () => {
  const r = new Reserve();
  r.stopped(4000, 1000);
  assert.ok(Math.abs(r.spare(1000) - 2.8) < 0.01);
  r.stopped(4000, 60_000);
  assert.equal(r.spare(60_000), RESERVE_MAX);
  assert.equal(r.spare(60_000 + GIVE_BACK_MS - 1), RESERVE_MAX);
  assert.equal(r.spare(60_000 + GIVE_BACK_MS), RESERVE_MAX - 1);
  assert.equal(r.spare(60_000 + 10 * GIVE_BACK_MS), 0);
});

test('V118-103 low latency off: the listed end is real, nothing is added', () => {
  assert.equal(liveConfig(false, undefined, 5).liveSyncDuration, 8);
  assert.equal(maxLatency(false, false, 5), 20);
});

test('V118-103 the speed-up leaves the kept part alone', () => {
  const run = (kept: number) => {
    const s = new Steer();
    s.kept = kept;
    let rate = 1;
    for (let t = 0; t < 10; t += 0.25) rate = s.step(t, 3);
    return rate;
  };
  assert.ok(run(0) > 1, 'as before: 3 s spare is burnt');
  assert.equal(run(2.4), 1);
});
