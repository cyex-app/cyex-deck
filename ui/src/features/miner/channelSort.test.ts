import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { MinedChannel } from '../../ipc/bindings/MinedChannel.ts';
import { cut, earnLines, formatGain, formatMinutes, formatStreak, nextSort, parseSort, parseView, sortRows, subParts } from './channelSort.ts';

const num = (r: { v: number | null }) => r.v;
const rows = [{ v: 5 }, { v: null }, { v: 9 }, { v: 1 }, { v: null }];

test('toggle: new column highest first, same column flips', () => {
  const a = nextSort(null, 'points');
  assert.deepEqual(a, { key: 'points', dir: 'desc' });
  assert.deepEqual(nextSort(a, 'points'), { key: 'points', dir: 'asc' });
  assert.deepEqual(nextSort(nextSort(a, 'points'), 'points'), { key: 'points', dir: 'desc' });
  assert.deepEqual(nextSort(a, 'streak'), { key: 'streak', dir: 'desc' });
});

test('sort: nulls last both ways, stable', () => {
  assert.deepEqual(sortRows(rows, num, { key: 'points', dir: 'desc' }).map(num), [9, 5, 1, null, null]);
  assert.deepEqual(sortRows(rows, num, { key: 'points', dir: 'asc' }).map(num), [1, 5, 9, null, null]);
  const same = [{ v: 2, n: 'a' }, { v: 2, n: 'b' }];
  assert.deepEqual(sortRows(same, num, { key: 'points', dir: 'asc' }).map((r) => r.n), ['a', 'b']);
});

test('no sort keeps list order', () => {
  assert.deepEqual(sortRows(rows, num, null), rows);
});

test('cut: first 20, or all', () => {
  const list = Array.from({ length: 57 }, (_, i) => i);
  assert.equal(cut(list, false).hidden, 37);
  assert.equal(cut(list, false).shown.length, 20);
  assert.equal(cut(list, true).hidden, 0);
  assert.equal(cut(list, true).shown.length, 57);
  assert.equal(cut(list.slice(0, 20), false).hidden, 0);
});

test('minutes', () => {
  assert.equal(formatMinutes(0), '0m');
  assert.equal(formatMinutes(12), '12m');
  assert.equal(formatMinutes(65), '1h 05m');
  assert.equal(formatMinutes(60), '1h 00m');
  assert.equal(formatMinutes(754), '12h 34m');
});

test('gain and streak cells', () => {
  assert.equal(formatGain(null), '–');
  assert.equal(formatGain(1234), '+1.234');
  assert.equal(formatGain(0), '0');
  assert.equal(formatGain(-50), '−50');
  assert.equal(formatStreak(null), '–');
  assert.equal(formatStreak(12), '12');
});

test('history lines', () => {
  assert.deepEqual(
    earnLines([
      { kind: 'watch', count: 12, points: 120 },
      { kind: 'bet', count: 1, points: -100 },
    ]),
    ['Watching ×12 (+120)', 'Bets placed ×1 (−100)'],
  );
  assert.deepEqual(earnLines([]), []);
});

const info = (o: Partial<MinedChannel>) => ({ live: true, streamMinutes: null, game: null, title: null, viewers: null, ...o }) as MinedChannel;

test('sub line leaves unknown parts out', () => {
  assert.equal(subParts(undefined), null);
  assert.equal(subParts(info({ live: false })), null);
  assert.deepEqual(subParts(info({})), []);
  assert.deepEqual(subParts(info({ streamMinutes: 34, game: 'Chess', title: 'Cup', viewers: 1234 }))!.map((p) => p.text), [
    '34m this stream',
    'Chess',
    'Cup',
    '1.234 viewers',
  ]);
  assert.equal(subParts(info({ viewers: 1 }))![0].text, '1 viewer');
});

test('stored sort', () => {
  assert.deepEqual(parseSort('{"key":"session","dir":"asc"}'), { key: 'session', dir: 'asc' });
  assert.equal(parseSort('{"key":"nope","dir":"asc"}'), null);
  assert.equal(parseSort('garbage'), null);
  assert.equal(parseSort(null), null);
});

test('V116-07 the tab read back is list or follows, else the fallback', () => {
  assert.equal(parseView('follows', 'list'), 'follows');
  assert.equal(parseView('list', 'follows'), 'list');
  assert.equal(parseView(null, 'follows'), 'follows');
  assert.equal(parseView('bogus', 'list'), 'list');
});

test('V116-06 600 skipped follows show 20 at first, all on request', () => {
  const skipped = Array.from({ length: 600 }, (_, i) => i);
  assert.deepEqual([cut(skipped, false).shown.length, cut(skipped, false).hidden], [20, 580]);
  assert.equal(cut(skipped, true).shown.length, 600);
});
