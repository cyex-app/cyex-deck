import assert from 'node:assert/strict';
import { test } from 'node:test';

import { VOD_STILL_LOOKS, VOD_TRIES, VodStall } from './vodStall.ts';

const looks = (w: VodStall, n: number, pos: (i: number) => number, on = true) => Array.from({ length: n }, (_, i) => w.look(pos(i), on));

test('V119-07 a recording that stands still with video ahead is loaded again', () => {
  const w = new VodStall();
  w.look(0.12, true);
  const r = looks(w, VOD_STILL_LOOKS, () => 0.12);
  assert.deepEqual(r, [...Array(VOD_STILL_LOOKS - 1).fill(false), true]);
});

test('V119-07 not while it plays, jumps, is paused or waits for the network', () => {
  const w = new VodStall();
  assert.ok(!looks(w, 60, (i) => i * 0.25).includes(true), 'plays slowly');
  assert.ok(!looks(w, 60, (i) => (i % 5) * 100).includes(true), 'the user jumps about');
  assert.ok(!looks(w, 60, () => 7, false).includes(true), 'paused, or nothing loaded');
  // The wait before doesn't count.
  assert.ok(!looks(w, VOD_STILL_LOOKS - 1, () => 7).includes(true));
});

test('V119-07 three tries, and new ones after it has played', () => {
  const w = new VodStall();
  w.look(5, true);
  assert.equal(looks(w, 100, () => 5).filter(Boolean).length, VOD_TRIES);
  looks(w, 12, (i) => 5 + i);
  w.look(50, true);
  assert.equal(looks(w, 100, () => 50).filter(Boolean).length, VOD_TRIES);
  w.reset();
  w.look(50, true);
  assert.equal(looks(w, 100, () => 50).filter(Boolean).length, VOD_TRIES, 'a new start');
});
