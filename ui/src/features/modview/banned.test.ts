import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { BannedUser } from '../../ipc/bindings/BannedUser';
import type { ModLine } from '../../ipc/bindings/ModLine';
import { banChanges, lookupOf, mergeBans, shownBans } from './banned.ts';

const ban = (login: string, reason = '', expiresAt = ''): BannedUser => ({
  userId: login,
  userLogin: login,
  userName: login.toUpperCase(),
  expiresAt,
  createdAt: '2026-12-01T00:00:00Z',
  reason,
  moderatorLogin: 'm',
  moderatorName: 'M',
});

const line = (action: string, login: string, ts: number, past = false): ModLine => ({
  id: `${action}${login}${ts}`,
  ts,
  group: 'ban',
  action,
  moderator: null,
  target: { login, name: login },
  secs: null,
  reason: '',
  about: '',
  from: null,
  past,
});

test('V114-11 search covers names and reasons', () => {
  const l = [ban('spammer', 'links'), ban('troll', 'caps')];
  assert.equal(shownBans(l, '').length, 2);
  assert.deepEqual(shownBans(l, '@SPAM').map((b) => b.userLogin), ['spammer']);
  assert.deepEqual(shownBans(l, 'caps').map((b) => b.userLogin), ['troll']);
});

test('V114-11 a lookup is offered only for a login not loaded', () => {
  const l = [ban('spammer')];
  assert.equal(lookupOf(l, 'spammer'), null);
  assert.equal(lookupOf(l, '@Other_1'), 'other_1');
  assert.equal(lookupOf(l, 'two words'), null);
  assert.equal(lookupOf(l, 'x'), null);
});

test('V114-11 the list follows live actions', () => {
  const acts = [line('unbanned', 'Bob', 5), line('lifted the timeout on', 'amy', 6), line('timed out', 'cat', 7), line('unbanned', 'old', 1)];
  assert.deepEqual(banChanges(acts, 2), { lifted: ['bob', 'amy'], reload: true });
  assert.deepEqual(banChanges([line('banned', 'x', 9, true)], 0), { lifted: [], reload: false });
  assert.equal(banChanges([line('warned', 'x', 9)], 0).reload, false);
});

test('V114-11 pages merge without doubles', () => {
  assert.deepEqual(mergeBans([ban('a')], [ban('a'), ban('b')]).map((b) => b.userLogin), ['a', 'b']);
});
