import { test } from 'node:test';
import assert from 'node:assert/strict';
import { Burst, dropByLogin, Sweep } from './menuCache.ts';

test('V113-33 the cache drops one channel, every account', () => {
  const c = new Map([['a|x', 1], ['a|', 2], ['ab|x', 3], ['b|x', 4]]);
  dropByLogin(c, 'a');
  assert.deepEqual([...c.keys()], ['ab|x', 'b|x']);
});

test('V113-33 an empty login drops them all', () => {
  const c = new Map([['a|x', 1], ['b|x', 2]]);
  dropByLogin(c, '');
  assert.equal(c.size, 0);
});

test('V113-33 a burst of pushes flushes once, with each login once', async () => {
  const out: string[][] = [];
  const b = new Burst(10, (l) => out.push(l));
  for (let i = 0; i < 300; i++) b.push(i % 2 ? 'a' : 'b');
  await new Promise((r) => setTimeout(r, 40));
  assert.equal(out.length, 1);
  assert.deepEqual(out[0].sort(), ['a', 'b']);
  b.push('a');
  await new Promise((r) => setTimeout(r, 40));
  assert.equal(out.length, 2);
});

test('V113-33 an all-chats push covers the rest', async () => {
  const out: string[][] = [];
  const b = new Burst(5, (l) => out.push(l));
  b.push('a');
  b.push('');
  await new Promise((r) => setTimeout(r, 30));
  assert.deepEqual(out, [['']]);
});

test('V114 the sweep empties a cache nobody reads, then stops', (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const cache = new Map([['a|', 1]]);
  let runs = 0;
  const s = new Sweep(60_000, () => {
    runs++;
    if (runs === 2) cache.clear();
    return cache.size > 0;
  });
  s.arm();
  s.arm();
  t.mock.timers.tick(60_000);
  assert.equal(runs, 1, 'armed once');
  assert.equal(cache.size, 1);
  t.mock.timers.tick(60_000);
  assert.equal(runs, 2, 'again while entries are left');
  assert.equal(cache.size, 0);
  t.mock.timers.tick(600_000);
  assert.equal(runs, 2, 'stops once empty');
});
