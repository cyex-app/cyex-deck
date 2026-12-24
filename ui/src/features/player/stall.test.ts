import assert from 'node:assert/strict';
import { test } from 'node:test';

import { MASTER_WAIT_MS } from './recheck.ts';
import { CLEAR_CHECKS, CLEAR_NEW_CHECKS, STALL_MS, START_MS, stallStart, stallStep, type StallAction, type StallState } from './stall.ts';
import { StallWatch } from './stallWatch.ts';

/** Runs checks once a second; `pos(t)` is the play head at t ms. Returns the actions by time. */
function run(until: number, pos: (t: number) => number, o: { active?: (t: number) => boolean; ready?: (t: number) => boolean } = {}) {
  let s: StallState = stallStart(0, pos(0));
  const out: [number, StallAction][] = [];
  for (let t = 1000; t <= until; t += 1000) {
    const r = stallStep(s, { now: t, pos: pos(t), active: o.active?.(t) ?? true, ready: o.ready?.(t) ?? true });
    s = r.s;
    if (r.action !== 'none') out.push([t, r.action]);
  }
  return out;
}

test('d-4 a moving stream never stalls', () => {
  assert.deepEqual(run(60_000, (t) => t / 1000), []);
});

test('d-4 stuck 10 s: says so and reopens, then every 10 s', () => {
  assert.deepEqual(run(35_000, () => 5), [
    [STALL_MS, 'retry'],
    [2 * STALL_MS, 'retry'],
    [3 * STALL_MS, 'retry'],
  ]);
});

test('d-4 not before 10 s', () => {
  assert.deepEqual(run(9000, () => 5), []);
});

test('d-4 progress clears it', () => {
  // Stuck until 14 s, plays from there.
  const out = run(40_000, (t) => (t < 14_000 ? 5 : 5 + (t - 14_000) / 1000));
  assert.deepEqual(out, [
    [STALL_MS, 'retry'],
    [14_000 + CLEAR_CHECKS * 1000, 'clear'],
  ]);
});

test('rd-3 a reopen that plays a moment and stalls again keeps the note, retries 10 s after each try', () => {
  // Each try plays 2 s (from 3 s after it), then sticks.
  const pos = (t: number) => {
    if (t <= STALL_MS) return 5;
    const since = (t - STALL_MS) % STALL_MS;
    return 100 + Math.min(Math.max(since - 3000, 0), 2000) / 1000;
  };
  assert.deepEqual(run(35_000, pos), [
    [STALL_MS, 'retry'],
    [2 * STALL_MS, 'retry'],
    [3 * STALL_MS, 'retry'],
  ]);
});

test("rd-3 a seek's big jump isn't steady play", () => {
  const out = run(25_000, (t) => (t <= 11_000 ? 5 : 5 + (t - 11_000) * 0.01), { ready: () => true });
  // Moves 0.01 s a second: too slow to count.
  assert.deepEqual(out, [
    [STALL_MS, 'retry'],
    [2 * STALL_MS, 'retry'],
  ]);
  const jump = run(25_000, (t) => (t <= 12_000 ? 5 : t < 14_000 ? 60 : 60 + (t - 14_000) / 1000));
  assert.deepEqual(jump, [
    [STALL_MS, 'retry'],
    [14_000 + CLEAR_CHECKS * 1000, 'clear'],
  ]);
});

test("d-4 a reopen's jump isn't progress until it plays", () => {
  // The new source puts the play head at 50 s, but nothing plays (not ready).
  const out = run(25_000, (t) => (t < 11_000 ? 5 : 50), { ready: (t) => t < 11_000 });
  assert.deepEqual(out, [
    [STALL_MS, 'retry'],
    [2 * STALL_MS, 'retry'],
  ]);
});

test('d-4 paused, held or in an ad break: no stall, and it clears', () => {
  assert.deepEqual(run(30_000, () => 5, { active: () => false }), []);
  const out = run(20_000, () => 5, { active: (t) => t < 12_000 });
  assert.deepEqual(out, [
    [STALL_MS, 'retry'],
    [12_000, 'clear'],
  ]);
});

/** qd-3 Like `run`, with program date times: `date(t)` at the play head, `edge(t)` the playlist's newest. */
function runDated(until: number, pos: (t: number) => number, date: (t: number) => number | null, edge: (t: number) => number | null) {
  let s: StallState = stallStart(0, pos(0));
  const out: [number, StallAction][] = [];
  for (let t = 1000; t <= until; t += 1000) {
    const r = stallStep(s, { now: t, pos: pos(t), active: true, ready: true, date: date(t), edge: edge(t) });
    s = r.s;
    if (r.action !== 'none') out.push([t, r.action]);
  }
  return out;
}

test('qd-3 a reopen that replays the last segments of a stuck stream keeps the note', () => {
  const W = 100_000;
  // Plays till 6 s (content up to W + 6 s), then sticks. From 17 s each try replays 4 s of old
  // content (W + 2..6 s) on a new play head, then sticks again.
  const replay = (t: number) => (t < 17_000 ? null : Math.min(((t - 17_000) % STALL_MS) / 1000, 4));
  const pos = (t: number) => (replay(t) === null ? Math.min(t, 6000) / 1000 : 50 + replay(t)!);
  const date = (t: number) => (replay(t) === null ? W + Math.min(t, 6000) : W + 2000 + replay(t)! * 1000);
  assert.deepEqual(runDated(45_000, pos, date, () => W + 6000), [
    [16_000, 'retry'],
    [26_000, 'retry'],
    [36_000, 'retry'],
  ]);
});

test('qd-3 the stuck stream goes on: it tries at once and clears on new content', () => {
  const W = 100_000;
  // Stuck at W + 6 s from 6 s on. At 30 s the playlist grows; from 32 s new content plays.
  const pos = (t: number) => (t < 32_000 ? Math.min(t, 6000) / 1000 : 200 + (t - 32_000) / 1000);
  const date = (t: number) => (t < 32_000 ? W + Math.min(t, 6000) : W + 40_000 + (t - 32_000));
  const edge = (t: number) => (t < 30_000 ? W + 6000 : W + t);
  // New content counts from the jump to it (32 s) on.
  assert.deepEqual(runDated(40_000, pos, date, edge), [
    [16_000, 'retry'],
    [26_000, 'retry'],
    [30_000, 'retry'],
    [32_000 + (CLEAR_NEW_CHECKS - 1) * 1000, 'clear'],
  ]);
});

test('qd-3 a playlist that grows while nothing plays waits the 10 s', () => {
  const W = 100_000;
  const out = runDated(30_000, (t) => Math.min(t, 6000) / 1000, (t) => W + Math.min(t, 6000), (t) => W + 8000 + t);
  assert.deepEqual(out, [
    [16_000, 'retry'],
    [26_000, 'retry'],
  ]);
});

// V116-17 The check fed by the watch (stallWatch.ts), simulated on a 10 ms clock: `pos(t)` the
// play head, `seeks` when a seek (ours or an hls.js nudge) jumps it, `frames(t)` frames
// presented in the 10 ms ending at t (null: not counted), `loading(t)` nothing buffered yet.
function sim(
  until: number,
  pos: (t: number) => number,
  o: { phase?: number; seeks?: number[]; frames?: (t: number) => number | null; loading?: (t: number) => boolean } = {},
) {
  const w = new StallWatch();
  w.rebase(pos(0), 0);
  let s: StallState = stallStart(0, pos(0));
  const out: [number, StallAction][] = [];
  const phase = o.phase ?? 0;
  for (let t = 10; t <= until; t += 10) {
    const p = pos(t);
    if (o.seeks?.includes(t)) {
      // The seek: seeking, its timeupdate, then seeked.
      w.seeking();
      w.time(p, t, false);
      w.seeked(p, t);
    } else if (t % 250 === 0) w.time(p, t, false);
    const f = o.frames?.(t);
    if (f) w.frames += f;
    if ((t - phase) % 1000 !== 0 || t < 1000) continue;
    w.time(p, t, false);
    const took = w.take(o.frames ? o.frames(t) !== null : false);
    const r = stallStep(s, { now: t, pos: p, active: true, ready: false, clock: took.clock, frames: took.frames, loading: o.loading?.(t) ?? false });
    s = r.s;
    if (r.action !== 'none') out.push([t, r.action]);
  }
  return { out, w };
}

/** 0.9 s of each second plays; the last 100 ms the clock holds (unready). */
const stutter = (t: number) => Math.floor(t / 1000) * 0.9 + Math.min(t % 1000, 900) / 1000;

test('V116-17 (a) 0.9 s of every second plays: never stalled, whatever the check phase', () => {
  for (let phase = 0; phase < 1000; phase += 100) {
    assert.deepEqual(sim(60_000 + phase, stutter, { phase }).out, [], `phase ${phase}`);
  }
});

test('V116-17 (b) nudges on a frozen clock are no play: retry at 10 s, then every 10 s', () => {
  const nudges = [3000, 6000, 9000];
  const pos = (t: number) => 5 + nudges.filter((n) => t >= n).length * 0.1;
  assert.deepEqual(sim(30_000, pos, { seeks: nudges }).out, [
    [STALL_MS, 'retry'],
    [2 * STALL_MS, 'retry'],
    [3 * STALL_MS, 'retry'],
  ]);
  // hls.js-style: a 0.1 s nudge every 200 ms (the old check never stalled on this).
  const every = Array.from({ length: 200 }, (_, i) => (i + 1) * 200);
  const creep = (t: number) => 5 + Math.floor(t / 200) * 0.1;
  const r = sim(20_000, creep, { seeks: every });
  assert.deepEqual(r.out, [
    [STALL_MS, 'retry'],
    [2 * STALL_MS, 'retry'],
  ]);
  assert.ok(r.w.counts.jumps >= 99);
});

test('V116-17 an unannounced jump or a jump back is no play', () => {
  const pos = (t: number) => (t < 4000 ? 5 : t < 7000 ? 65 : 0);
  assert.deepEqual(sim(10_000, pos).out, [[STALL_MS, 'retry']]);
});

test('V116-17 frames presented on a frozen clock: the picture moves, no stall; recorded', () => {
  const r = sim(30_000, () => 5, { frames: (t) => (t % 30 === 0 ? 1 : 0) });
  assert.deepEqual(r.out, []);
  assert.ok(r.w.counts.framesOnly >= 29);
});

test('V116-17 the clock moves with no frame (sound, frozen picture): play as before; recorded', () => {
  const r = sim(30_000, (t) => t / 1000, { frames: () => 0 });
  assert.deepEqual(r.out, []);
  assert.ok(r.w.counts.clockOnly >= 29);
});

test('V116-17 (c) a slow master (9, 12, 21 s) gets the loader’s time, then plays', () => {
  for (const ms of [9000, 12_000, 21_000, 41_000]) {
    const pos = (t: number) => (t < ms + 1000 ? 0 : (t - ms - 1000) / 1000);
    assert.deepEqual(sim(ms + 30_000, pos, { loading: (t) => t < ms + 500 }).out, [], `${ms}`);
  }
});

test('V116-17 (c) a load that never gets media is tried again at START_MS, not at 10 s', () => {
  assert.deepEqual(sim(START_MS + 20_000, () => 0, { loading: () => true }).out, [[START_MS, 'retry']]);
});

test('V116-17 (c) the stall clock starts when media is in', () => {
  // Buffered at 12 s (between the checks at 11 and 12 s), the picture never moves: 10 s from the
  // last check that saw it loading.
  assert.deepEqual(sim(23_000, () => 0, { loading: (t) => t < 12_000 }).out, [[21_000, 'retry']]);
});

test('V116-17 (c, e) a reopen or media recovery that loads 12 s gets no second try; it clears', () => {
  // Frozen from 0; tried at 10 s; the reopen (or recovery) buffers at 24 s and plays from 25 s.
  const pos = (t: number) => (t < 25_000 ? 5 : 5 + (t - 25_000) / 1000);
  const out = sim(40_000, pos, { loading: (t) => t > STALL_MS && t < 24_000 }).out;
  assert.deepEqual(out, [
    [STALL_MS, 'retry'],
    [25_000 + CLEAR_CHECKS * 1000, 'clear'],
  ]);
  // Still frozen once it has media: the next try STALL_MS after that.
  const stuck = sim(40_000, () => 5, { loading: (t) => t > STALL_MS && t < 24_000 }).out;
  assert.deepEqual(stuck, [
    [STALL_MS, 'retry'],
    [23_000 + STALL_MS, 'retry'],
  ]);
});

test('V116-19 a start is not tried again while its master playlist may still come', () => {
  assert.ok(START_MS > MASTER_WAIT_MS, 'a reopen before the master’s wait asked a slow master again');
  const r = sim(MASTER_WAIT_MS, () => 0, { loading: () => true });
  assert.deepEqual(r.out, []);
});

/** V118-73 A stream whose timestamps start over at 5 s: the picture is dated `off` ms ahead for 2 s, then
 *  stands still until 18 s and plays on from there. */
const startsOver = (off: number) =>
  runDated(
    60_000,
    (t) => (t < 7000 ? t / 1000 : t < 18_000 ? 7 : 7 + (t - 18_000) / 1000),
    (t) => 100_000 + (t < 5000 ? t : t < 7000 ? t + off : t < 18_000 ? 7000 : t - 3000),
    (t) => 100_000 + t + 4000,
  );

test('V118-73 a picture dated minutes ahead for a moment doesn’t keep a playing stream reopening', () => {
  const right = startsOver(0);
  assert.equal(right.at(-1)?.[1], 'clear');
  assert.ok(right.length <= 3, JSON.stringify(right));
  assert.deepEqual(startsOver(600_000), right);
});
