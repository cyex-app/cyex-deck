import assert from 'node:assert/strict';
import { test } from 'node:test';

import { ordered, pinsOf, PINS_KEY, togglePin, whyNot } from './rewardPins.ts';

function memory(start?: string) {
  const data = new Map<string, string>(start ? [[PINS_KEY, start]] : []);
  return { getItem: (k: string) => data.get(k) ?? null, setItem: (k: string, v: string) => void data.set(k, v) };
}

test('V114-29 pins are kept per channel and toggle', () => {
  const s = memory();
  assert.deepEqual(togglePin('Chan', 'a', s), ['a']);
  assert.deepEqual(togglePin('chan', 'b', s), ['a', 'b']);
  assert.deepEqual(pinsOf('other', s), []);
  assert.deepEqual(togglePin('chan', 'a', s), ['b']);
  assert.deepEqual(pinsOf('CHAN', s), ['b']);
  assert.deepEqual(togglePin('chan', 'b', s), []);
  assert.equal(JSON.parse(s.getItem(PINS_KEY)!).chan, undefined);
});

test('V114-29 broken storage reads as no pins', () => {
  assert.deepEqual(pinsOf('x', memory('not json')), []);
  assert.deepEqual(pinsOf('x', memory('[1]')), []);
  assert.deepEqual(pinsOf('x', memory('{"x":[1,"a"]}')), ['a']);
  assert.deepEqual(pinsOf('x', null), []);
});

test('V114-29 order: redeemable first, pinned before the rest, cheaper first', () => {
  const r = (id: string, cost: number, reason: string | null = null) => ({ id, cost, reason });
  const got = ordered([r('a', 10), r('b', 5, 'Paused'), r('c', 50), r('d', 7), r('e', 1, 'Paused')], ['c', 'b']).map((x) => x.id);
  assert.deepEqual(got, ['c', 'd', 'a', 'b', 'e']);
});

test('V114-29 why not: Twitch reason, else a running cooldown', () => {
  const now = Date.parse('2026-12-11T10:00:00Z');
  assert.equal(whyNot('Paused', null, now), 'Paused');
  assert.equal(whyNot(null, null, now), null);
  assert.equal(whyNot(null, '2026-12-11T09:59:00Z', now), null);
  assert.equal(whyNot(null, '2026-12-11T10:00:30Z', now), 'On cooldown');
  assert.equal(whyNot(null, '2026-12-11T10:05:00Z', now), 'On cooldown, 5 min');
});
