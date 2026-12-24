import assert from 'node:assert/strict';
import { test } from 'node:test';

import { listen, outputRuns, WAIT, type Clock } from './output.ts';

const now = () => Promise.resolve();
const clock = (step: number, state = 'running'): Clock & { closed: boolean } => {
  let t = 0;
  return { state, closed: false, get currentTime() { return (t += step); }, resume: now, async close() { this.closed = true; } };
};

test('V118-66 an output that stands is found out, one that runs is seen at once', async () => {
  let waited = 0;
  const pause = async (ms: number) => void (waited += ms);
  const good = clock(0.02);
  assert.equal(await outputRuns(() => good, pause), true);
  assert.ok(waited < 500 && good.closed);
  waited = 0;
  // As measured: a first 10 ms and nothing more.
  const hung = clock(0);
  assert.equal(await outputRuns(() => hung, pause), false);
  assert.ok(waited >= WAIT && hung.closed);
  // Not allowed to start, or no AudioContext at all: no reason to go without captions.
  assert.equal(await outputRuns(() => clock(0, 'suspended'), pause), true);
  assert.equal(await outputRuns(() => { throw new Error('no'); }, pause), true);
});

function ears(...answers: boolean[]) {
  const log: string[] = [];
  let again: (() => void) | undefined;
  const e = listen({
    runs: async () => answers.shift() ?? true,
    capture: () => (log.push('capture'), () => log.push('let go')),
    deaf: (v) => log.push(v ? 'deaf' : 'hears'),
    hung: () => log.push('hung'),
    later: (fn) => ((again = fn), () => log.push('called off')),
  });
  return { e, log, left: () => answers.length, again: () => again?.(), settle: () => new Promise((r) => setTimeout(r, 0)) };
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
