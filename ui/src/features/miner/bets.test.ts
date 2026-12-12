import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { RecentBet } from '../../ipc/bindings/RecentBet';
import { chip, cut, summary } from './bets.ts';

const bet = (state: RecentBet['state'], resultPoints: number | null): RecentBet => ({
  eventId: 'e',
  channelId: 'c',
  channel: 'Ch',
  title: 't',
  outcome: 'o',
  points: 500,
  state,
  resultPoints,
  at: 0,
});

test('summary leaves out zero parts', () => {
  assert.equal(summary([]), '');
  assert.equal(summary([bet('open', null)]), '1 bet this session · 1 open');
  const list = [bet('won', 2000), bet('won', 500), bet('lost', -500), bet('open', null)];
  assert.equal(summary(list), '4 bets this session · 2 won · 1 lost · 1 open · net +2.000');
});

test('summary net sign and refunds', () => {
  assert.equal(summary([bet('lost', -1500)]), '1 bet this session · 1 lost · net −1.500');
  assert.equal(summary([bet('refunded', 0)]), '1 bet this session · 1 refunded');
  assert.equal(summary([bet('won', 500), bet('lost', -500)]), '2 bets this session · 1 won · 1 lost');
});

test('summary groups big counts', () => {
  assert.equal(summary(Array.from({ length: 1000 }, () => bet('refunded', 0))), '1.000 bets this session · 1.000 refunded');
});

test('chips', () => {
  assert.deepEqual(chip(bet('open', null)), { text: 'Open', tone: '' });
  assert.deepEqual(chip(bet('won', 1250)), { text: 'Won +1.250', tone: 'pos' });
  assert.deepEqual(chip(bet('lost', -500)), { text: 'Lost −500', tone: 'neg' });
  assert.deepEqual(chip(bet('refunded', 0)), { text: 'Refunded', tone: '' });
});

test('cut', () => {
  assert.deepEqual(cut([1, 2, 3], 2), [1, 2]);
  assert.deepEqual(cut([1, 2], 10), [1, 2]);
  assert.deepEqual(cut([1, 2], -1), []);
});
