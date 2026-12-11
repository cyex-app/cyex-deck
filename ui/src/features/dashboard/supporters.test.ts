import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { DashSub } from '../../ipc/bindings/DashSub.ts';
import { giftLine, shownSubs, subName, tierLabel } from './supporters.ts';

const sub = (login: string, over: Partial<DashSub> = {}): DashSub => ({
  userId: login,
  userLogin: login,
  userName: login.toUpperCase(),
  tier: '1000',
  planName: 'Channel Subscription',
  isGift: false,
  gifterLogin: '',
  gifterName: '',
  ...over,
});

test('V114-21 tiers read as Tier 1 to 3', () => {
  assert.equal(tierLabel('1000'), 'Tier 1');
  assert.equal(tierLabel('3000'), 'Tier 3');
  assert.equal(tierLabel(''), 'Sub');
  assert.equal(tierLabel('4000'), 'Sub');
});

test('V114-21 a gift names who gave it', () => {
  assert.equal(giftLine(sub('a')), '');
  assert.equal(giftLine(sub('a', { isGift: true, gifterName: 'Bob' })), 'Gifted by Bob');
  assert.equal(giftLine(sub('a', { isGift: true })), 'Gifted');
  assert.equal(subName(sub('a', { userName: '' })), 'a');
});

test('V114-21 search covers name, login and gifter; the loaded order stays unless sorted', () => {
  const list = [sub('zed', { tier: '3000' }), sub('amy', { isGift: true, gifterLogin: 'bob', gifterName: 'Bob' }), sub('kim', { tier: '2000' })];
  assert.deepEqual(shownSubs(list, '', null).map((s) => s.userLogin), ['zed', 'amy', 'kim']);
  assert.deepEqual(shownSubs(list, 'BOB', null).map((s) => s.userLogin), ['amy']);
  assert.deepEqual(shownSubs(list, 'k', null).map((s) => s.userLogin), ['kim']);
  assert.deepEqual(shownSubs(list, '', { key: 'tier', desc: true }).map((s) => s.userLogin), ['zed', 'kim', 'amy']);
  assert.deepEqual(shownSubs(list, '', { key: 'name', desc: false }).map((s) => s.userLogin), ['amy', 'kim', 'zed']);
  assert.deepEqual(shownSubs(list, '', null, true).map((s) => s.userLogin), ['amy']);
});
