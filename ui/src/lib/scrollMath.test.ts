// V116-33 The precise glide (test plan U1-U8: .claude/runs/2026-12-19-scroll/test-plan.md).
import assert from 'node:assert/strict';
import { test } from 'node:test';

import { aim, atBottom, carry, clampTop, FINE_RATE, type Glide, moves, NOTCH_PX, notches, step, WHEEL_RATE, wheelStep } from './scrollMath.ts';

const MAX = 1000;

/** Frames at `hz` until it lands (or `ms` pass): every position, and the time it landed. */
function run(g: Glide, hz: number, max = MAX, ms = 2000): { tops: number[]; landed: number; g: Glide } {
  const tops: number[] = [];
  const dt = 1000 / hz;
  for (let t = dt; t <= ms; t += dt) {
    const f = step(g, dt, max);
    g = f.glide;
    tops.push(g.pos);
    if (f.done) return { tops, landed: t, g };
  }
  return { tops, landed: Infinity, g };
}

test('notches: 120 per notch; touchpads and free wheels are not notches', () => {
  assert.equal(notches(-120, 100, 0), 1);
  assert.equal(notches(240, -200, 0), -2);
  assert.equal(notches(-37, 30, 0), 0);
  assert.equal(notches(undefined, 3, 1), 1);
  assert.equal(notches(undefined, 1, 2), 0);
});

test('U4 wheel vs touchpad: notches follow slowly, pixel steps quickly, pages stay native', () => {
  assert.deepEqual(wheelStep(-120, 100, 0), { px: NOTCH_PX, rate: WHEEL_RATE });
  assert.deepEqual(wheelStep(-37, 30, 0), { px: 30, rate: FINE_RATE });
  assert.equal(wheelStep(undefined, 1, 2), null);
  assert.equal(wheelStep(undefined, 0, 0), null);
  const fine = run(aim(null, 0, 30, MAX, FINE_RATE)!, 144);
  assert.ok(fine.landed < 200, `touchpad step lands fast (${fine.landed} ms)`);
  const wheel = run(aim(null, 0, NOTCH_PX, MAX, WHEEL_RATE)!, 144);
  assert.ok(wheel.landed > fine.landed);
});

test('U1 targets add up and clamp to the area at once', () => {
  let g: Glide | null = null;
  for (let i = 0; i < 50; i++) g = aim(g, 0, NOTCH_PX, MAX, WHEEL_RATE) ?? g;
  assert.equal(g!.to, MAX);
  assert.equal(aim(g, 0, NOTCH_PX, MAX, WHEEL_RATE), null, 'at the end: the wheel goes on to the area around');
  assert.equal(aim(null, 0, -NOTCH_PX, MAX, WHEEL_RATE), null);
  assert.equal(clampTop(-5, MAX), 0);
  assert.equal(clampTop(5, -10), 0);
  assert.equal(moves(999.5, 10, MAX), false);
  assert.ok(atBottom(999.2, MAX));
});

test('U2 never past the target or the ends, always closer', () => {
  for (const [from, by] of [
    [0, 900],
    [800, 900],
    [500, -900],
  ]) {
    const g = aim(null, from, by, MAX, WHEEL_RATE)!;
    const r = run(g, 60);
    let prev = from;
    for (const top of r.tops) {
      assert.ok(top >= 0 && top <= MAX);
      assert.ok(Math.abs(g.to - top) <= Math.abs(g.to - prev) + 1e-9, 'monotonic');
      assert.ok(by > 0 ? top <= g.to : top >= g.to, 'no overshoot');
      prev = top;
    }
  }
});

test('U3 the same glide at 60, 144 and 360 Hz', () => {
  const g = aim(null, 0, NOTCH_PX, MAX, WHEEL_RATE)!;
  const at100 = [60, 144, 360].map((hz) => {
    let x = g;
    // 100 ms in whole frames of that rate.
    const n = Math.round(hz / 10);
    for (let i = 0; i < n; i++) x = step(x, 100 / n, MAX).glide;
    return x.pos;
  });
  assert.ok(Math.max(...at100) - Math.min(...at100) < 1, `at 100 ms: ${at100}`);
  const lands = [60, 144, 360].map((hz) => run(g, hz));
  for (const r of lands) assert.equal(r.g.pos, NOTCH_PX, 'U8 lands exactly');
  const ts = lands.map((r) => r.landed);
  assert.ok(Math.max(...ts) - Math.min(...ts) <= 1000 / 60 + 1e-9, `landing times ${ts}`);
});

test('U6 carried by an outside move (lines put in above); bottom glides keep to the bottom', () => {
  const g = aim(null, 100, NOTCH_PX, MAX, WHEEL_RATE)!;
  const c = carry(g, 40);
  assert.equal(c.pos, 140);
  assert.equal(c.to, 320);
  const b = aim(null, 900, NOTCH_PX, MAX, WHEEL_RATE)!;
  assert.ok(b.bottom);
  assert.equal(carry(b, 40).to, b.to);
  // The chat grew: the glide follows to the new bottom and lands there.
  assert.equal(run(b, 144, 1200).g.pos, 1200);
});

test('U8 content shrank under a glide: the target follows the end', () => {
  const g: Glide = { pos: 0, to: 900, rate: WHEEL_RATE, bottom: false };
  assert.equal(run(g, 60, 600).g.pos, 600);
});
