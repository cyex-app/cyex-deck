import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { Tab } from '../../ipc/bindings/Tab';
import type { TabGroup } from '../../ipc/bindings/TabGroup';
import { type BarItem, reuseItems, sameSet } from './barItems.ts';

const tab = (id: string) => ({ id }) as unknown as Tab;
const group = (id: string) => ({ id }) as unknown as TabGroup;

const a = tab('a');
const b = tab('b');
const c = tab('c');
const g = group('g');

const rows = (): BarItem[] => [
  { kind: 'group', group: g, count: 2 },
  { kind: 'tab', tab: a, color: 'red' },
  { kind: 'tab', tab: b, color: 'red' },
  { kind: 'tab', tab: c },
];

test('V115-T3 a rebuild with nothing changed keeps the old list itself', () => {
  const prev = rows();
  assert.equal(reuseItems(prev, rows()), prev);
});

test('V115-T3 the first build is taken as it is', () => {
  const next = rows();
  assert.equal(reuseItems([], next), next);
});

test('V115-T3 rows that stayed keep their objects; a changed one is new', () => {
  const prev = rows();
  const next = rows();
  next[2] = { kind: 'tab', tab: b, color: 'blue' };
  const out = reuseItems(prev, next);
  assert.notEqual(out, prev);
  assert.equal(out[0], prev[0]);
  assert.equal(out[1], prev[1]);
  assert.equal(out[2], next[2]);
  assert.equal(out[3], prev[3]);
});

test('V115-T3 a new tab object for the same id is a new row', () => {
  const prev = rows();
  const next = rows();
  const a2 = tab('a');
  next[1] = { kind: 'tab', tab: a2, color: 'red' };
  const out = reuseItems(prev, next);
  assert.equal((out[1] as { tab: Tab }).tab, a2);
});

test('V115-T3 a group count that changed is a new row', () => {
  const prev = rows();
  const next = rows();
  next[0] = { kind: 'group', group: g, count: 3 };
  assert.equal(reuseItems(prev, next)[0], next[0]);
});

test('V115-T3 reordered or left-out rows: same objects, new list in the new order', () => {
  const prev = rows();
  const next = [rows()[3], rows()[0], rows()[1]];
  const out = reuseItems(prev, next);
  assert.notEqual(out, prev);
  assert.deepEqual(out, [prev[3], prev[0], prev[1]]);
  assert.equal(out[0], prev[3]);
});

test('V115-T3 a group row and a tab row never stand in for each other', () => {
  const prev: BarItem[] = [{ kind: 'tab', tab: tab('g:x') }];
  const next: BarItem[] = [{ kind: 'group', group: group('x'), count: 1 }];
  assert.equal(reuseItems(prev, next)[0], next[0]);
});

test('V115-T3 the same ids keep the old set', () => {
  const prev = new Set(['a', 'b']);
  assert.equal(sameSet(prev, new Set(['b', 'a'])), prev);
  const empty = new Set<string>();
  assert.equal(sameSet(empty, new Set()), empty);
  const other = new Set(['a', 'c']);
  assert.equal(sameSet(prev, other), other);
  const more = new Set(['a', 'b', 'c']);
  assert.equal(sameSet(prev, more), more);
});
