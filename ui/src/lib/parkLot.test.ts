import assert from 'node:assert/strict';
import { test } from 'node:test';

import { Lot, MAX_PARKED, MAX_WAIT_MS } from './parkLot.ts';

/** A clock and an idle queue run by hand. */
function setup() {
  let now = 0;
  const timers = new Map<number, { at: number; f: () => void }>();
  let next = 1;
  const idles: (() => void)[] = [];
  const log: string[] = [];
  const lot = new Lot({
    setTimer: (f, ms) => (timers.set(next, { at: now + ms, f }), next++),
    clearTimer: (t) => void timers.delete(t as number),
    idle: (f) => void idles.push(f),
  });
  const tick = (ms: number) => {
    now += ms;
    for (const [id, t] of [...timers]) if (t.at <= now) (timers.delete(id), t.f());
  };
  const idle = () => idles.splice(0).forEach((f) => f());
  const car = (name: string) => () => log.push(name);
  return { lot, log, tick, idle, car, timers };
}

test('L151 the old player goes after the new one plays, not before, and after that frame', () => {
  const { lot, log, idle, car, timers } = setup();
  lot.add(car('a'));
  assert.deepEqual(log, [], 'nothing released on the switch');
  lot.played();
  assert.deepEqual(log, [], 'not inside the playing event');
  idle();
  assert.deepEqual(log, ['a']);
  assert.equal(lot.size, 0);
  assert.equal(timers.size, 0, 'its timer went with it');
  lot.played();
  idle();
  assert.deepEqual(log, ['a'], 'released once');
});

test('L151 nothing plays (an offline tab): released after the wait, on idle', () => {
  const { lot, log, tick, idle, car } = setup();
  lot.add(car('a'));
  tick(MAX_WAIT_MS - 1);
  idle();
  assert.deepEqual(log, []);
  tick(1);
  assert.deepEqual(log, []);
  idle();
  assert.deepEqual(log, ['a']);
});

test('L151 fast switching keeps at most MAX_PARKED, the oldest goes first', () => {
  const { lot, log, idle, car } = setup();
  const names = ['a', 'b', 'c', 'd'].slice(0, MAX_PARKED + 2);
  for (const n of names) lot.add(car(n));
  assert.deepEqual(log, names.slice(0, 2), 'the extra ones at once, oldest first');
  assert.equal(lot.size, MAX_PARKED);
  lot.played();
  idle();
  assert.deepEqual(log, names);
});

test('L151 the page goes: everything parked or queued is released at once, once', () => {
  const { lot, log, idle, car, tick } = setup();
  lot.add(car('a'));
  lot.played();
  lot.add(car('b'));
  lot.flush();
  assert.deepEqual(log, ['a', 'b'], 'the queued one too, in order');
  idle();
  tick(MAX_WAIT_MS);
  assert.deepEqual(log, ['a', 'b']);
});

test('L151 a release that throws leaves the others going', () => {
  const { lot, log, idle, car } = setup();
  lot.add(() => {
    throw new Error('torn');
  });
  lot.add(car('b'));
  lot.played();
  idle();
  assert.deepEqual(log, ['b']);
  assert.equal(lot.size, 0);
});
