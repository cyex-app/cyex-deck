import assert from 'node:assert/strict';
import { test } from 'node:test';

import { AGAIN, listen, outputRuns, SOON, WAIT, type Clock } from './output.ts';

const now = () => Promise.resolve();
const clock = (step: number, state = 'running'): Clock & { closed: boolean } => {
  let t = 0;
  return { state, closed: false, get currentTime() { return (t += step); }, resume: now, async close() { this.closed = true; } };
};

test('V118-66 an output that stands is found out, one that runs is seen at once', async () => {
  let waited = 0;
  const pause = async (ms: number) => void (waited += ms);
  const good = clock(0.02);
  assert.equal(await outputRuns(() => good, pause), 'runs');
  assert.ok(waited < 500 && good.closed);
  waited = 0;
  // As measured: a first 10 ms and nothing more.
  const hung = clock(0);
  assert.equal(await outputRuns(() => hung, pause), 'hangs');
  assert.ok(waited >= WAIT && hung.closed);
  // V118-77 Not allowed to start: nothing is known yet.
  assert.equal(await outputRuns(() => clock(0, 'suspended'), pause), 'unknown');
  // No AudioContext at all: no reason to go without captions.
  assert.equal(await outputRuns(() => { throw new Error('no'); }, pause), 'runs');
});

function ears(...said: (boolean | 'unknown')[]) {
  const answers = said.map((a) => (a === 'unknown' ? a : a ? 'runs' : 'hangs'));
  const log: string[] = [];
  let again: (() => void) | undefined;
  let after = 0;
  const e = listen({
    runs: async () => answers.shift() ?? 'runs',
    capture: () => (log.push('capture'), () => log.push('let go')),
    deaf: (v) => log.push(v ? 'deaf' : 'hears'),
    hung: () => log.push('hung'),
    later: (fn, ms) => ((again = fn), (after = ms), () => log.push('called off')),
  });
  return { e, log, left: () => answers.length, after: () => after, again: () => again?.(), settle: () => new Promise((r) => setTimeout(r, 0)) };
}

test('V118-66 a player is never captured while the output hangs', async () => {
  const x = ears(false, false, true);
  await x.settle();
  assert.deepEqual(x.log, ['deaf']);
  x.again();
  await x.settle();
  assert.deepEqual(x.log, ['deaf', 'deaf']);
  // The device is back: captions start by themselves.
  x.again();
  await x.settle();
  assert.deepEqual(x.log, ['deaf', 'deaf', 'hears', 'capture']);
  x.e.stop();
  assert.equal(x.log.at(-1), 'let go');
});

test('V118-66 it lets go when the output stops, and only then', async () => {
  const x = ears(true, true, false);
  await x.settle();
  const sound = async (seconds: number, silent = true) => {
    for (let t = 0; t < seconds; t += 0.15) x.e.heard(silent, 0.15);
    await x.settle();
  };
  // A stream that really is silent: looked at once, then a minute later.
  await sound(11);
  await sound(50);
  assert.deepEqual([x.log, x.left()], [['hears', 'capture'], 1]);
  // Sound in between: counted anew.
  await sound(1, false);
  await sound(9);
  assert.equal(x.left(), 1);
  await sound(2);
  assert.deepEqual(x.log, ['hears', 'capture', 'let go', 'deaf', 'hung']);
  x.e.stop();
  assert.equal(x.log.at(-1), 'called off');
});

test('V118-66 captions switched off while it looks: nothing is captured', async () => {
  const x = ears(true);
  x.e.stop();
  await x.settle();
  assert.deepEqual(x.log, []);
});

test('V118-77 an output nobody can judge yet: captions run, and it looks again after 10 s', async () => {
  const x = ears('unknown', 'unknown', false, true);
  await x.settle();
  assert.deepEqual([x.log, x.after(), SOON], [['hears', 'capture'], SOON, 10_000]);
  x.again();
  await x.settle();
  assert.deepEqual([x.left(), x.log], [2, ['hears', 'capture']]);
  // Now it can be judged, and it hangs: let go, without waiting for silence.
  x.again();
  await x.settle();
  assert.deepEqual(x.log.slice(2), ['let go', 'deaf', 'hung']);
  assert.equal(x.after(), AGAIN);
});

test('V118-77 it turns out to run: no more looks', async () => {
  const x = ears('unknown', true, false);
  await x.settle();
  x.again();
  await x.settle();
  assert.equal(x.left(), 1);
  assert.ok(!x.log.includes('let go'));
});

test('V118-77 silence with an unknown answer: the capture stays, looked at again after 10 s, not 60', async () => {
  const x = ears(true, 'unknown', false);
  await x.settle();
  for (let t = 0; t < 11; t += 0.15) x.e.heard(true, 0.15);
  await x.settle();
  assert.deepEqual([x.log, x.after()], [['hears', 'capture'], SOON]);
  x.again();
  await x.settle();
  assert.ok(x.log.includes('hung'));
});
