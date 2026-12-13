import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { ChannelCard } from '../../ipc/bindings/ChannelCard.ts';
import { applyUpdate } from './followsUpdate.ts';

const card = (id: string, viewers: number | null): ChannelCard => ({
  id,
  login: id,
  name: id,
  avatar: null,
  stream:
    viewers === null
      ? null
      : { title: '', viewers, startedAt: 's', rerun: false, game: null, tags: [] },
  lastLive: 's',
  lastGame: null,
  lastTitle: null,
});

const ids = (l: ChannelCard[] | null) => l?.map((c) => c.id);

test('the whole list keeps unchanged objects (V115-L2)', () => {
  const prev = [card('a', 1), card('b', null)];
  const next = applyUpdate(prev, { kind: 'full', version: 2, cards: [card('a', 1), card('b', 3)] });
  assert.equal(next?.[0], prev[0]);
  assert.notEqual(next?.[1], prev[1]);
  assert.deepEqual(applyUpdate(null, { kind: 'full', version: 1, cards: [card('a', 1)] }), [card('a', 1)]);
});

test('nothing new leaves the very same list (V115-L2)', () => {
  const prev = [card('a', 1)];
  assert.equal(applyUpdate(prev, { kind: 'unchanged', version: 4 }), prev);
  assert.equal(applyUpdate(null, { kind: 'unchanged', version: 4 }), null);
});

test('changed cards swap in, the rest stay the same objects (V115-L2)', () => {
  const prev = [card('a', 1), card('b', null), card('c', 5)];
  const next = applyUpdate(prev, { kind: 'changed', version: 5, order: null, cards: [card('c', 9)] });
  assert.deepEqual(ids(next), ['a', 'b', 'c']);
  assert.equal(next?.[0], prev[0]);
  assert.equal(next?.[1], prev[1]);
  assert.equal(next?.[2].stream?.viewers, 9);
});

test('a new order adds and drops cards (V115-L2)', () => {
  const prev = [card('a', 1), card('b', null)];
  const next = applyUpdate(prev, { kind: 'changed', version: 6, order: ['new', 'a'], cards: [card('new', 2)] });
  assert.deepEqual(ids(next), ['new', 'a']);
  assert.equal(next?.[1], prev[0]);
});

test('a change that names a card the page lacks asks for the whole list (V115-L2)', () => {
  const prev = [card('a', 1)];
  assert.equal(applyUpdate(prev, { kind: 'changed', version: 7, order: ['a', 'x'], cards: [] }), null);
  assert.equal(applyUpdate(null, { kind: 'changed', version: 7, order: null, cards: [card('a', 1)] }), null);
});
