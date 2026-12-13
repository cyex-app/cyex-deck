import assert from 'node:assert/strict';
import { test } from 'node:test';

import { clampEnd, Counter, gateFor, type Piece, rateCuts } from './counter.ts';

const S = 1000;
const secs = (ps: Piece<string>[]) => ps.reduce((n, p) => n + (p.endMs - p.startMs), 0) / S;

/** A player that plays visibly from t=0, media following the wall clock. */
function playing(gate = 10 * S): Counter<string> {
  const c = new Counter('a', gate);
  c.set(0, 0, { playing: true, visible: true });
  return c;
}

test('nothing counts until 10 s, then those 10 s count too', () => {
  const c = playing();
  assert.deepEqual(c.flush(5 * S, 5), []);
  const out = c.flush(12 * S, 12);
  assert.equal(secs(out), 12);
  assert.equal(out[0].play, true);
});

test('zapping: 5 s per channel adds nothing', () => {
  const c = playing();
  c.cut(5 * S, 5, 0, { ctx: 'b', opening: true });
  c.cut(10 * S, 5, 0, { ctx: 'c', opening: true });
  c.stop(15 * S, 5);
  assert.deepEqual(c.flush(16 * S, null), []);
});

test('a category change splits the piece but keeps the gate', () => {
  const c = playing();
  c.cut(6 * S, 6, 6, { ctx: 'b' });
  const out = c.flush(11 * S, 11);
  assert.deepEqual(out.map((p) => p.ctx), ['a', 'b']);
  assert.equal(secs(out), 11);
});

test('paused stops counting; a wait under 3 s counts as watched', () => {
  const c = playing();
  c.wait(20 * S, 20);
  c.resume(22 * S, 20);
  c.stop(30 * S, 28);
  assert.equal(secs(c.flush(31 * S, null)), 30);
  assert.equal(c.counting, false);
});

test('from 3 s on, the piece ends where the wait began', () => {
  const c = playing();
  c.wait(20 * S, 20);
  c.resume(30 * S, 20);
  c.stop(40 * S, 30);
  assert.equal(secs(c.flush(41 * S, null)), 30);
});

test('a long wait seen only by the flush ends there too', () => {
  const c = playing();
  c.wait(20 * S, 20);
  const out = c.flush(60 * S, 20);
  assert.equal(secs(out), 20);
  assert.equal(c.counting, false);
  c.resume(61 * S, 20);
  assert.equal(c.counting, true);
});

test('a flush inside a short wait keeps going', () => {
  const c = playing();
  c.wait(29 * S, 29);
  assert.equal(secs(c.flush(30 * S, 29)), 30);
  c.resume(31 * S, 29);
  c.stop(40 * S, 38);
  assert.equal(secs(c.flush(40 * S, null)), 10);
});

test('visible / audible matrix', () => {
  const cases: [boolean, boolean, boolean, boolean][] = [
    // visible, audible, heard → counts
    [true, false, true, true],
    [true, true, false, true],
    [false, true, true, true],
    [false, true, false, false],
    [false, false, true, false],
  ];
  for (const [visible, audible, heard, counts] of cases) {
    const c = new Counter('a');
    c.set(0, 0, { playing: true, visible, audible, heard });
    assert.equal(c.counting, counts, JSON.stringify({ visible, audible, heard }));
  }
});

test('a hidden muted tab adds nothing; unmuting starts counting', () => {
  const c = new Counter('a');
  c.set(0, 0, { playing: true, visible: false, audible: false });
  assert.deepEqual(c.flush(30 * S, 30), []);
  c.set(30 * S, 30, { audible: true });
  assert.equal(secs(c.flush(45 * S, 45)), 15);
});

test('seeking ends the piece at the estimate, a new piece starts after', () => {
  const c = playing();
  c.set(12 * S, null, { playing: false });
  c.cut(12 * S, null, 500);
  c.set(13 * S, 500, { playing: true });
  const out = c.flush(20 * S, 507);
  assert.deepEqual(
    out.map((p) => [p.from, p.to]),
    [
      [0, 12],
      [500, 507],
    ],
  );
});

test('a new source mid-play cuts without losing the gate', () => {
  const c = playing();
  c.cut(8 * S, 8, 8);
  assert.equal(secs(c.flush(12 * S, 12)), 12);
});

test('sleep: wall time bigger than the media time is clamped to media + 2 s', () => {
  const c = playing();
  // 10 min asleep, the media moved 15 s.
  const out = c.flush(615 * S, 15);
  assert.equal(secs(out), 17);
});

test('speed 2×: real time counts, media moves at the speed', () => {
  const c = playing();
  c.cut(0, 0, 0, { rate: 2 });
  const out = c.flush(20 * S, 40);
  assert.equal(secs(out), 20);
  assert.deepEqual([out[0].from, out[0].to], [0, 40]);
});

test('clamp: end before start, clock jumps', () => {
  assert.equal(clampEnd(10 * S, 5 * S, 0, 10, 1), 10 * S);
  assert.equal(clampEnd(0, 100 * S, 0, 10, 1), 12 * S);
  assert.equal(clampEnd(0, 100 * S, null, null, 1), 100 * S);
  assert.equal(clampEnd(0, 100 * S, 50, 10, 1), 100 * S);
});

test('clips: 3 s gate, or the whole clip when shorter; one play per opening', () => {
  assert.equal(gateFor('live'), 10 * S);
  assert.equal(gateFor('clip', 30), 3 * S);
  assert.equal(gateFor('clip', 2), 1800);
  const c = playing(gateFor('clip', 30));
  const first = c.flush(4 * S, 4);
  assert.equal(first[0].play, true);
  // Loops: a seek to 0, more time, no new play.
  c.cut(30 * S, 30, 0);
  const more = c.flush(40 * S, 10);
  assert.ok(more.length > 0);
  assert.ok(more.every((p) => !p.play));
});

test('drop: stats off mid-play loses the open piece and sends nothing', () => {
  const c = playing();
  c.flush(15 * S, 15);
  c.drop();
  assert.deepEqual(c.flush(30 * S, 30), []);
  assert.equal(c.counting, false);
});

test('stop keeps what passed the gate for the last flush', () => {
  const c = playing();
  c.stop(30 * S, 30);
  assert.equal(c.pending, true);
  assert.equal(secs(c.flush(31 * S, null)), 30);
  assert.equal(c.pending, false);
});

test('live steering between 0.95 and 1.05 keeps one piece a minute', () => {
  // V115-ST3 Before: every steering step cut a piece, up to 20 a minute per player.
  const c = playing();
  let media = 0;
  let at = 0;
  for (const rate of [0.95, 1, 1.05, 1, 0.95, 1]) {
    media += 10 * rate;
    at += 10 * S;
    assert.equal(rateCuts('live', 1, rate), false);
    c.nudge(rate);
  }
  const out = c.flush(at, media);
  assert.equal(out.length, 1);
  assert.equal(secs(out), 60);
});

test('a slow steered minute is not clamped short', () => {
  // 60 s at 0.95: 57 s of media. The clamp allows for the slowest speed, not the last.
  const c = playing();
  c.nudge(0.95);
  c.nudge(1);
  assert.equal(secs(c.flush(60 * S, 57)), 60);
});

test('only a real speed change on a VOD or clip ends the piece', () => {
  assert.equal(rateCuts('live', 1, 2), false);
  assert.equal(rateCuts('vod', 1, 1.05), false);
  assert.equal(rateCuts('vod', 1, 1.5), true);
  assert.equal(rateCuts('clip', 0.5, 1), true);
  assert.equal(rateCuts('vod', 1.5, 1.5), false);
});
