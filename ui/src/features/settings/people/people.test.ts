import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

import { ENTRIES, PAGES } from '../registry/index.ts';
import { buildIndex, search } from '../search.ts';
import { afterChange, findPeople, type Person } from './people.ts';

const p = (login: string, name = login): Person => ({ key: login, id: login, login, name });

test('V118-32 the search takes a login or a display name in any script', () => {
  const list = [p('bob', 'Bob'), p('cjk_name', '非常に長い'), p('rtl', 'مستخدم')];
  const found = (q: string) => findPeople(list, q).map((x) => x.login);
  assert.deepEqual(found(' @BO '), ['bob']);
  assert.deepEqual(found('長い'), ['cjk_name']);
  assert.deepEqual(found('مست'), ['rtl']);
  assert.equal(found('').length, 3);
  assert.deepEqual(found('zzz'), []);
});

test('V118-32 a block or unblock elsewhere updates the open list', () => {
  const u = (id: string) => ({ id, login: `u${id}`, name: '' });
  const list = [u('1'), u('2')];
  const ids = (account: string, id: string, blocked: boolean) =>
    afterChange(list, 'me', { account, user: u(id), blocked }).map((x) => x.id);
  assert.deepEqual(ids('me', '3', true), ['3', '1', '2']);
  assert.deepEqual(ids('me', '2', true), ['2', '1'], 'never twice');
  assert.deepEqual(ids('me', '1', false), ['2']);
  assert.deepEqual(ids('other', '1', false), ['1', '2']);
});

test('V118-32 the settings search finds all three lists, under old and new words', () => {
  const docs = buildIndex(ENTRIES, PAGES);
  const top = (q: string) => search(docs, q).slice(0, 6).map((h) => h.entry.id);
  for (const [q, id] of [
    ['blocked', 'highlights:blockedList'],
    ['block list', 'highlights:blockedList'],
    ['unblock', 'highlights:blockedList'],
    ['ignored', 'highlights.never'],
    ['ignored highlights', 'highlights.never'],
    ['never highlight', 'highlights.never'],
    ['bots', 'highlights.never'],
    ['muted', 'highlights.hiddenUsers'],
    ['hidden', 'highlights.hiddenUsers'],
  ]) {
    assert.ok(top(q).includes(id), `${q}: ${top(q)}`);
  }
  assert.equal(ENTRIES.find((e) => e.id === 'highlights.never')?.page, 'ignores');
});

test('V118-32 long lists build only the rows near the view', () => {
  const src = readFileSync(new URL('./PeopleList.svelte', import.meta.url), 'utf8');
  assert.match(src, /<WindowedGrid /);
});
