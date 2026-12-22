import assert from 'node:assert/strict';
import { test } from 'node:test';
import { JilBadges } from './jiltv.ts';

test('JilTV batches names by channel, shares repeated names and caches misses', async () => {
  const calls: string[][] = [];
  const store = new JilBadges(async (room, users) => {
    calls.push([room, ...users]);
    return { abc: [room, 'image'] };
  });
  const shown: string[] = [];
  for (const room of ['first', 'first', 'second']) {
    store.watch(room, 'abc', (badge) => { if (badge) shown.push(badge[0]); });
  }
  store.watch('first', 'none', () => {});
  store.watch('first', 'gone', () => {})?.();
  store.watch('first', 'bad,name', () => {});
  await store.flush();
  await store.flush();
  store.watch('first', 'none', () => {});
  await store.flush();
  assert.deepEqual(calls, [['first','abc','none'], ['second','abc']]);
  assert.deepEqual(shown, ['first','first','second']);
});

test('a burst of 1,001 different names keeps every batch at 100 or fewer', async () => {
  const sizes: number[] = [];
  const store = new JilBadges(async (_, users) => { sizes.push(users.length); return {}; });
  for (let i = 0; i <= 1000; i++) store.watch('test', 'user' + i, () => {});
  for (let i = 0; i < 11; i++) await store.flush();
  assert.deepEqual(sizes, [...Array(10).fill(100), 1]);
});
