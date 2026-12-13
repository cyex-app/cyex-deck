// Run with `npm run test:ui` (Node's built-in test runner, no extra packages).

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { FRESH_MS, MAX_LISTS, Recent, accountKey, isFresh, mergeInPlace, refreshInPlace } from './listCache.ts';

test('Recent lets the oldest go first and tells who left (V115-08)', () => {
  const gone: string[] = [];
  const r = new Recent<number>(3, (k) => gone.push(k));
  r.set('a', 1);
  r.set('b', 2);
  r.set('c', 3);
  // Reading makes it the most recent, so b is now the oldest.
  assert.equal(r.get('a'), 1);
  r.set('d', 4);
  assert.deepEqual(gone, ['b']);
  assert.deepEqual(r.keys(), ['c', 'a', 'd']);
  // Setting a key again is no eviction.
  r.set('c', 30);
  assert.deepEqual(gone, ['b']);
  assert.deepEqual(r.keys(), ['a', 'd', 'c']);
  assert.equal(r.size, 3);
});

test('Recent delete, deleteWhere and clear report each entry once (V115-08)', () => {
  const gone: string[] = [];
  const r = new Recent<string>(MAX_LISTS, (k) => gone.push(k));
  for (const k of ['x1', 'y1', 'x2', 'y2']) r.set(k, k[0]);
  r.delete('nope');
  r.delete('y1');
  r.deleteWhere((_k, v) => v === 'x');
  assert.deepEqual(gone, ['y1', 'x1', 'x2']);
  r.clear();
  assert.deepEqual(gone, ['y1', 'x1', 'x2', 'y2']);
  assert.equal(r.size, 0);
  assert.equal(r.get('y2'), undefined);
});

test('isFresh: untouched under two minutes, stale after, never loaded or a clock that went back (V115-08)', () => {
  const now = 1_000_000;
  assert.equal(isFresh(now - 1000, now), true);
  assert.equal(isFresh(now - FRESH_MS + 1, now), true);
  assert.equal(isFresh(now - FRESH_MS, now), false);
  assert.equal(isFresh(0, now), false);
  assert.equal(isFresh(now + 5000, now), false);
});

interface Card {
  id: string;
  viewers: number;
  live?: boolean;
}

const byId = (c: Card) => c.id;

test('refreshInPlace updates cards where they are: nothing added, moved or dropped (V115-08)', () => {
  const shown: Card[] = [
    { id: 'a', viewers: 10 },
    { id: 'b', viewers: 5 },
    { id: 'c', viewers: 1 },
  ];
  // Twitch's new order puts b first, c ended, d is new.
  const fresh: Card[] = [
    { id: 'b', viewers: 50 },
    { id: 'a', viewers: 10 },
    { id: 'd', viewers: 7 },
  ];
  const out = refreshInPlace(shown, fresh, byId);
  assert.deepEqual(out.map(byId), ['a', 'b', 'c']);
  assert.equal(out[1].viewers, 50);
  // Unchanged cards keep their objects, so nothing that shows them runs again.
  assert.equal(out[0], shown[0]);
  assert.equal(out[2], shown[2]);
});

test('refreshInPlace hands back the same list when nothing changed (V115-08)', () => {
  const shown: Card[] = [{ id: 'a', viewers: 1 }];
  assert.equal(refreshInPlace(shown, [{ id: 'a', viewers: 1 }], byId), shown);
  assert.equal(refreshInPlace(shown, [], byId), shown);
  const empty: Card[] = [];
  assert.equal(refreshInPlace(empty, [{ id: 'a', viewers: 1 }], byId), empty);
});

test('refreshInPlace leaves an item when keep says so (a team member who went offline) (V115-08)', () => {
  const shown: Card[] = [
    { id: 'a', viewers: 1, live: true },
    { id: 'b', viewers: 1, live: true },
  ];
  const fresh: Card[] = [
    { id: 'a', viewers: 9, live: false },
    { id: 'b', viewers: 9, live: true },
  ];
  const out = refreshInPlace(shown, fresh, byId, (x, y) => x.live === y.live);
  assert.equal(out[0], shown[0]);
  assert.equal(out[1].viewers, 9);
});

test('mergeInPlace adds only what changed for items still listed (V115-08)', () => {
  const prev = { a: ['x'], b: ['y'] };
  assert.equal(mergeInPlace(prev, { a: ['x'] }, () => true), prev);
  assert.equal(mergeInPlace(prev, undefined, () => true), prev);
  // c isn't listed: left out.
  assert.equal(mergeInPlace(prev, { c: ['z'] }, (k) => k !== 'c'), prev);
  const out = mergeInPlace(prev, { b: ['y', 'w'], c: ['z'] }, () => true);
  assert.deepEqual(out, { a: ['x'], b: ['y', 'w'], c: ['z'] });
  assert.equal(out.a, prev.a);
});

test('accountKey changes with a sign-in, a sign-out or another default, not with order (V115-08)', () => {
  const a = { userId: '1', isDefault: true, features: ['follow'] };
  const b = { userId: '2', isDefault: false, features: [] };
  const both = accountKey([a, b]);
  assert.equal(accountKey([b, a]), both);
  assert.notEqual(accountKey([a]), both);
  assert.notEqual(accountKey([]), accountKey([a]));
  assert.notEqual(accountKey([{ ...a, isDefault: false }, { ...b, isDefault: true }]), both);
  // Losing the GQL sign-in (no paging) counts too.
  assert.notEqual(accountKey([{ ...a, features: [] }, b]), both);
});
