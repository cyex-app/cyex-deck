import assert from 'node:assert/strict';
import { test } from 'node:test';

import { stallStart, stallStep, STALL_MS } from './stall.ts';
import { playRefusal, shownOf, StallWatch } from './stallWatch.ts';

const near = (a: number, b: number) => assert.ok(Math.abs(a - b) < 1e-9, `${a} vs ${b}`);

test('V116-17 timeupdates add up the play between checks', () => {
  const w = new StallWatch();
  w.rebase(10, 0);
  for (let t = 250; t <= 1000; t += 250) w.time(10 + t / 1000, t, false);
  near(w.take(false).clock, 1);
  assert.equal(w.take(false).clock, 0, 'take resets');
});

test('V116-17 seeks are never play: ours, hls.js nudges, hole skips', () => {
  const w = new StallWatch();
  w.rebase(5, 0);
  // A nudge: seeking, then a timeupdate at the new spot, then seeked.
  w.seeking();
  w.time(5.1, 100, false);
  w.seeked(5.1, 120);
  w.time(5.1, 250, false);
  // Seeking still set when the check reads the element.
  w.time(5.3, 400, true);
  const t = w.take(false);
  assert.equal(t.clock, 0);
  assert.equal(t.jumps, 1);
});

test('V116-17 an unannounced jump or a step backwards is no play', () => {
  const w = new StallWatch();
  w.rebase(5, 0);
  w.time(65, 250, false);
  w.time(0, 500, false);
  const t = w.take(false);
  assert.equal(t.clock, 0);
  assert.equal(t.jumps, 2);
});

test('V116-17 steering at 1.05x and late events still count', () => {
  const w = new StallWatch();
  w.rebase(0, 0);
  w.time(1.05, 1000, false, 1.05);
  near(w.take(false).clock, 1.05);
});

test('V116-17 frames: null when not counted; clock-only and frames-only are recorded', () => {
  const w = new StallWatch();
  w.rebase(0, 0);
  w.time(1, 1000, false);
  assert.equal(w.take(false).frames, null);
  assert.equal(w.counts.clockOnly, 0, 'nothing recorded without a frame count');
  w.time(2, 2000, false);
  assert.equal(w.take(true).frames, 0);
  assert.equal(w.counts.clockOnly, 1);
  w.frames = 30;
  assert.equal(w.take(true).frames, 30);
  assert.equal(w.counts.framesOnly, 1);
});

test('V116-17 (d) play() refusals: AbortError quiet, the rest kept by name', () => {
  assert.deepEqual(playRefusal(new DOMException('x', 'AbortError')), { name: 'AbortError', quiet: true });
  assert.deepEqual(playRefusal(new DOMException('x', 'NotAllowedError')), { name: 'NotAllowedError', quiet: false });
  assert.deepEqual(playRefusal(null), { name: 'Error', quiet: false });
  assert.deepEqual(playRefusal({ name: 42 }), { name: 'Error', quiet: false });
});

test('L164 frames count off Linux only: WebKitGTK\'s total is no running count', () => {
  const q = { totalVideoFrames: 900, droppedVideoFrames: 12 };
  assert.equal(shownOf(q, 'windows'), 888);
  assert.equal(shownOf(q, 'linux'), null);
  assert.equal(shownOf(null, 'windows'), null);
});

test('L164 a count that falls back and climbs while the clock stands would hide a stall; the clock alone finds it', () => {
  // WebKitGTK-like: the total drops to a few and climbs again; the play head doesn't move.
  const totals = [400, 3, 9, 15, 2, 8, 14, 20, 4, 10, 16, 22];
  const run = (os: string) => {
    let s = stallStart(0, 30);
    let at: number | null = null;
    let retried = false;
    totals.forEach((total, i) => {
      const now = (i + 1) * 1000;
      const shown = shownOf({ totalVideoFrames: total, droppedVideoFrames: 0 }, os);
      const frames = shown !== null && at !== null ? Math.max(0, shown - at) : null;
      at = shown;
      const r = stallStep(s, { now, pos: 30, active: true, ready: true, clock: 0, frames });
      s = r.s;
      if (r.action === 'retry') retried = true;
    });
    return retried;
  };
  assert.ok(totals.length * 1000 > STALL_MS);
  assert.equal(run('windows'), false, 'counted, the climbs read as play');
  assert.equal(run('linux'), true, 'clock only: stalled');
});
