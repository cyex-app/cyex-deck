import assert from 'node:assert/strict';
import { test } from 'node:test';

import { afterSwitch, ASLEEP_MAX, canSleep, keptTabs } from './keptTabs.ts';

const all = () => true;
const base = { recent: [] as string[], shown: null, held: null, ok: all };

test('V114-M52 the tabs left go first, up to two', () => {
  assert.equal(ASLEEP_MAX, 2);
  let recent: string[] = [];
  recent = afterSwitch({ ...base, recent, shown: 'b' }, 'a');
  assert.deepEqual(recent, ['a']);
  recent = afterSwitch({ ...base, recent, shown: 'c' }, 'b');
  assert.deepEqual(recent, ['b', 'a']);
  recent = afterSwitch({ ...base, recent, shown: 'd' }, 'c');
  assert.deepEqual(recent, ['c', 'b'], 'the oldest goes');
  recent = afterSwitch({ ...base, recent, shown: 'b' }, 'd');
  assert.deepEqual(recent, ['d', 'c'], 'the one shown is never asleep');
});

test('V114-M52 the held tab is kept on top and does not count', () => {
  const recent = afterSwitch({ ...base, recent: ['b', 'c'], shown: 'd', held: 'a' }, 'a');
  assert.deepEqual(recent, ['a', 'b', 'c']);
  // The held one stops: it counts again, and the oldest goes.
  assert.deepEqual(keptTabs({ ...base, recent, shown: 'd', held: null }), ['a', 'b']);
});

test('V114-M52 a tab that may not stay drops out and does not come back on its own', () => {
  const ok = (t: string) => t !== 'b';
  const recent = keptTabs({ ...base, recent: ['a', 'b', 'c'], shown: 'x', ok });
  assert.deepEqual(recent, ['a', 'c'], 'closed, popped out, left out of the bar, or a kind that cannot sleep');
  assert.deepEqual(keptTabs({ ...base, recent: ['a'], shown: 'x' }), ['a'], 'nothing older fills the gap');
});

test('V114-M52 a view (home, settings) keeps the tabs; duplicates go', () => {
  assert.deepEqual(afterSwitch({ ...base, recent: ['b', 'a'], shown: null }, 'a'), ['a', 'b']);
  assert.deepEqual(afterSwitch({ ...base, recent: ['a', 'b'], shown: 'c' }, null), ['a', 'b']);
  assert.deepEqual(keptTabs({ ...base, recent: ['a', 'a', 'b'], shown: null }), ['a', 'b']);
});

test('V114-M52 nothing is kept when the cap is 0 or nothing may stay', () => {
  assert.deepEqual(keptTabs({ ...base, recent: ['a', 'b'], shown: 'c', max: 0 }), []);
  assert.deepEqual(keptTabs({ ...base, recent: ['a', 'b'], shown: 'c', ok: () => false }), []);
});

test('V114-M52 feed tiles and a chat replaying a VOD keep their tab from sleeping', () => {
  const none = () => false;
  assert.equal(canSleep([{ id: 'a', feed: null }], none), true);
  assert.equal(canSleep([{ id: 'a', feed: null }, { id: 'b', feed: 'Mentions' }], none), false);
  assert.equal(canSleep([{ id: 'a', feed: null }], (t) => t === 'a'), false);
});
