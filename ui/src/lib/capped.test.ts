import assert from 'node:assert/strict';
import { test } from 'node:test';

import { CappedMap, CappedSet, dropOldest, dropStale, LastRead, Recent, setCapped, useCapped } from './capped.ts';

test('setCapped keeps the newest and drops the oldest past the cap', () => {
  const m = new Map<string, number>();
  for (const [i, k] of ['a', 'b', 'c', 'd'].entries()) setCapped(m, k, i, 3);
  assert.deepEqual([...m.keys()], ['b', 'c', 'd']);
  setCapped(m, 'b', 9, 3);
  assert.deepEqual([...m.keys()], ['c', 'd', 'b'], 'a set again is the newest');
  assert.equal(m.get('b'), 9);
});

test('useCapped marks a key as used, so it outlives older ones', () => {
  const m = new Map([['a', 1], ['b', 2], ['c', 3]]);
  assert.equal(useCapped(m, 'a'), 1);
  assert.equal(useCapped(m, 'x'), undefined);
  assert.equal(m.has('x'), false, 'a miss adds nothing');
  setCapped(m, 'd', 4, 3);
  assert.deepEqual([...m.keys()], ['c', 'a', 'd']);
});

test('dropOldest and dropStale', () => {
  const m = new Map([['a', 1], ['b', 2], ['c', 3]]);
  dropOldest(m, 5);
  assert.equal(m.size, 3);
  dropOldest(m, 0);
  assert.equal(m.size, 0);
  const n = new Map([['a', 1], ['b', 20], ['c', 3]]);
  dropStale(n, (v) => v > 10);
  assert.deepEqual([...n.keys()], ['a', 'c']);
});

test('CappedMap drops the oldest set past its cap', () => {
  const m = new CappedMap<string, number>(2);
  m.set('a', 1).set('b', 2).set('a', 3).set('c', 4);
  assert.deepEqual([...m.entries()], [['a', 3], ['c', 4]]);
});

test('V114 Recent hands back the keys it pushed out, oldest first', () => {
  const r = new Recent<string>(3);
  assert.deepEqual(r.use('a'), []);
  r.use('b');
  r.use('c');
  assert.deepEqual(r.use('a'), [], 'a use moves it to the end');
  assert.deepEqual(r.use('d'), ['b']);
  assert.deepEqual(r.use('e'), ['c']);
  assert.equal(r.size, 3);
  r.delete('a');
  assert.deepEqual(r.use('f'), []);
});

test('V114 CappedSet keeps the newest keys', () => {
  const s = new CappedSet<number>(3);
  for (let i = 0; i < 10; i++) s.add(i);
  assert.deepEqual([...s], [7, 8, 9]);
  s.add(7);
  s.add(10);
  assert.deepEqual([...s], [9, 7, 10]);
});

/** The FFZ room-badge store's pattern (rooms.svelte.ts): a render asks for a key; a new key may drop
 *  others, and a dropped key its view still draws is asked again on the next draw. */
function roomsLike(max: number, keepMs: number) {
  const seen = new LastRead<string>(max, keepMs);
  const asked = new Set<string>();
  let asks = 0;
  const get = (k: string, now: number) => {
    if (asked.has(k)) return seen.read(k, now);
    asked.add(k);
    asks++;
    for (const old of seen.add(k, now)) asked.delete(old);
  };
  return { get, asks: () => asks, seen, asked };
}

test('V114-M40 a view drawing 40 channels past a cap of 30 asks each once, not in a loop', () => {
  const r = roomsLike(30, 10 * 60_000);
  const channels = Array.from({ length: 40 }, (_, i) => `c${i}`);
  let now = 0;
  for (let round = 0; round < 20; round++)
    for (const c of channels) {
      r.get(c, now);
      now += 50;
    }
  assert.equal(r.asks(), 40, 'no asks after the first round');
  assert.equal(r.seen.size, 40, 'over the cap while all are drawn');
});

test('V114-M40 LastRead drops only keys idle for keepMs, least recently read first', () => {
  const r = new LastRead<string>(3, 1000);
  assert.deepEqual(r.add('a', 0), []);
  r.add('b', 10);
  r.add('c', 20);
  r.read('a', 500);
  assert.deepEqual(r.add('d', 900), [], 'none idle long enough');
  assert.equal(r.size, 4);
  assert.deepEqual(r.add('e', 1015), ['b'], 'past the cap by 2, but only b is idle');
  assert.deepEqual(r.add('f', 2000), ['c', 'a'], 'oldest read first, down to the cap');
  assert.deepEqual([r.has('d'), r.has('e'), r.has('f')], [true, true, true]);
  r.read('zz', 0);
  assert.equal(r.has('zz'), false, 'a read adds nothing');
});

test('V114-M40 keys a view stopped drawing go once a new one comes', () => {
  const r = roomsLike(30, 10 * 60_000);
  for (let i = 0; i < 40; i++) r.get(`c${i}`, 0);
  // Ten minutes later only c0..c4 are still drawn.
  for (let i = 0; i < 5; i++) r.get(`c${i}`, 11 * 60_000);
  r.get('new', 11 * 60_000);
  assert.equal(r.seen.size, 30);
  for (let i = 0; i < 5; i++) assert.ok(r.asked.has(`c${i}`), `c${i} is still drawn and stays`);
});

test('V114-M41 Recent never pushes out a held key; the release lets the next use trim it', () => {
  const r = new Recent<string>(2);
  const releaseA = r.hold('a');
  r.use('a');
  const releaseB = r.hold('b');
  r.use('b');
  assert.deepEqual(r.use('c'), [], 'a and b are held');
  assert.deepEqual(r.use('d'), ['c']);
  assert.equal(r.size, 3);
  releaseA();
  releaseA();
  assert.deepEqual(r.use('e'), ['a', 'd'], 'released: the oldest go down to the cap');
  const again = r.hold('b');
  releaseB();
  assert.deepEqual(r.use('f'), ['e'], 'b is still held once');
  again();
  assert.deepEqual(r.use('g'), ['b']);
});
