import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { WatchCategoryRow, WatchChannelRow } from '../../ipc/stats.ts';
import { barWidth, categoryName, initials, moreText, sortCategories, sortChannels } from './lists.ts';

const ch = (name: string, secs: number, days: number, lastMs: number): WatchChannelRow => ({
  key: name,
  login: name.toLowerCase(),
  name,
  avatar: null,
  secs,
  days,
  lastMs,
});

const rows = [ch('xQc', 100, 3, 10), ch('Amouranth', 300, 1, 5), ch('bob', 100, 9, 30)];

test('channels sort four ways', () => {
  assert.deepEqual(sortChannels(rows, 'most').map((r) => r.name), ['Amouranth', 'bob', 'xQc']);
  assert.deepEqual(sortChannels(rows, 'name').map((r) => r.name), ['Amouranth', 'bob', 'xQc']);
  assert.deepEqual(sortChannels(rows, 'last').map((r) => r.name), ['bob', 'xQc', 'Amouranth']);
  assert.deepEqual(sortChannels(rows, 'days').map((r) => r.name), ['bob', 'xQc', 'Amouranth']);
});

test('channel search by name or login, case-insensitive; no match is empty', () => {
  assert.deepEqual(sortChannels(rows, 'most', 'XQ').map((r) => r.name), ['xQc']);
  assert.deepEqual(sortChannels(rows, 'most', 'zzz'), []);
  assert.equal(sortChannels(rows, 'most', '  ').length, 3);
});

test('categories: none shows as "No category" and sorts by that name', () => {
  const cats: WatchCategoryRow[] = [
    { name: 'Just Chatting', secs: 50, channels: 2, lastMs: 1 },
    { name: null, secs: 70, channels: 1, lastMs: 3 },
  ];
  assert.equal(categoryName(null), 'No category');
  assert.deepEqual(sortCategories(cats, 'name').map((c) => c.name), ['Just Chatting', null]);
  assert.deepEqual(sortCategories(cats, 'most').map((c) => c.name), [null, 'Just Chatting']);
  assert.deepEqual(sortCategories(cats, 'most', 'no cat').map((c) => c.name), [null]);
});

test('initials', () => {
  assert.equal(initials('Just Chatting'), 'JC');
  assert.equal(initials('VALORANT'), 'V');
  assert.equal(initials('Grand Theft Auto V'), 'GT');
  assert.equal(initials('Pokémon: Legends'), 'PL');
  assert.equal(initials(null), '?');
  assert.equal(initials('   '), '?');
});

test('bar widths and the +n chip', () => {
  assert.equal(barWidth(50, 100), 50);
  assert.equal(barWidth(1, 10_000), 1.5);
  assert.equal(barWidth(0, 100), 0);
  assert.equal(barWidth(5, 0), 0);
  assert.equal(moreText(3), '+3');
  assert.equal(moreText(0), '');
});
