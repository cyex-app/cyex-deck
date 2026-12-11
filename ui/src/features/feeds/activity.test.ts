import assert from 'node:assert/strict';
import { test } from 'node:test';

import { ACTIVITY_KINDS, chipsFor, dotKind, FILTER_KEY, flip, offKinds, saveOffKinds } from './activity.ts';

function memory(initial?: string) {
  const data = new Map<string, string>(initial === undefined ? [] : [[FILTER_KEY, initial]]);
  return { getItem: (k: string) => data.get(k) ?? null, setItem: (k: string, v: string) => void data.set(k, v) };
}

test('V114-37 every kind shows until switched off, and the choice is kept', () => {
  const store = memory();
  assert.equal(offKinds(store).size, 0);
  const off = flip(new Set(), 'raid');
  saveOffKinds(off, store);
  assert.deepEqual([...offKinds(store)], ['raid']);
  assert.deepEqual(chipsFor(off).filter((c) => !c.on).map((c) => c.key), ['raid']);
  assert.equal(chipsFor(off).length, ACTIVITY_KINDS.length);
  assert.equal(flip(off, 'raid').size, 0);
});

test('V114-37 unreadable or foreign stored values are ignored', () => {
  assert.equal(offKinds(memory('nope')).size, 0);
  assert.equal(offKinds(memory('{"a":1}')).size, 0);
  assert.deepEqual([...offKinds(memory('["bits","hype",3]'))], ['bits']);
  assert.equal(offKinds(null).size, 0);
});

test('V114-37 rows take a dot the feed list already knows', () => {
  assert.equal(dotKind('resub'), 'sub');
  assert.equal(dotKind('bits'), 'cheer');
  assert.equal(dotKind('raid'), 'raid');
});
