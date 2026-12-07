import { test } from 'node:test';
import assert from 'node:assert/strict';
import { MenuSlot } from './menuSlot.ts';

const tick = () => new Promise((r) => setTimeout(r, 0));

test('V113-33 the slot asks once, then again after an invalidation', async () => {
  let n = 0;
  const s = new MenuSlot(async () => ++n);
  s.invalidate();
  assert.equal(n, 0, 'never asked: nothing to refresh');
  s.load();
  s.load();
  await tick();
  assert.equal(s.value, 1);
  s.invalidate();
  assert.equal(s.value, 1, 'the old list stays until the new one is in');
  await tick();
  assert.equal(s.value, 2);
  assert.equal(n, 2);
});

test('V113-33 an older answer never replaces a newer one', async () => {
  const waits: Array<(v: number) => void> = [];
  const s = new MenuSlot(() => new Promise<number>((r) => waits.push(r)));
  s.load();
  s.invalidate();
  waits[1](2);
  await tick();
  waits[0](1);
  await tick();
  assert.equal(s.value, 2);
});

test('V113-33 a failed first ask is tried again on the next load', async () => {
  let n = 0;
  const s = new MenuSlot(async () => {
    if (++n === 1) throw new Error('x');
    return n;
  });
  s.load();
  await tick();
  assert.equal(s.value, null);
  s.load();
  await tick();
  assert.equal(s.value, 2);
});

test('V113-33 the slot says what it had and what it has now', async () => {
  let n = 0;
  const seen: Array<[number | null, number]> = [];
  const s = new MenuSlot(async () => ++n, (was, now) => seen.push([was, now]));
  s.load();
  await tick();
  s.invalidate();
  await tick();
  assert.deepEqual(seen, [[null, 1], [1, 2]]);
});
