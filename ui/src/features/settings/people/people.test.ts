import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

import { ENTRIES, PAGES } from '../registry/index.ts';
import { buildIndex, search } from '../search.ts';
import { afterChange, findPeople, FIRST, type Person, rowsOf, sortPeople } from './people.ts';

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

test('V118-33 A to Z by the shown name, any case; other scripts by login; stable', () => {
  const list = [p('zoe', 'Zoe'), p('cjk_name', '非常に長い'), p('bob', 'bob'), p('amy2', 'Émile'), p('dan10', 'Dan10'), p('dan9', 'dan9'), p('Bob', 'BOB')];
  const order = (l: Person[]) => sortPeople(l, (x) => x.name).map((x) => x.key);
  const want = order(list);
  assert.deepEqual(want.filter((k) => k.toLowerCase() !== 'bob'), ['cjk_name', 'dan9', 'dan10', 'amy2', 'zoe']);
  assert.ok(want.slice(0, 2).every((k) => k.toLowerCase() === 'bob'));
  assert.deepEqual(order([...list].reverse()), want, 'whatever order Twitch sends');
  assert.deepEqual(order([...list, p('carl', 'Carl')]).indexOf('carl'), 2, 'a new one goes to its place');
});

test('V118-33 five first, all when expanded, and the search looks at everyone', () => {
  const list = sortPeople(Array.from({ length: 1000 }, (_, i) => p(`user${i}`)), (x) => x.name);
  assert.equal(FIRST, 5);
  const keys = (q: string, open: boolean, l = list) => rowsOf(l, q, open).map((x) => x.key);
  assert.deepEqual(keys('', false), ['user0', 'user1', 'user2', 'user3', 'user4']);
  assert.equal(keys('', true).length, 1000);
  assert.deepEqual(keys('user99', false).slice(0, 2), ['user99', 'user990'], 'found without expanding');
  assert.deepEqual(keys('', false, list.filter((x) => x.key !== 'user1')), ['user0', 'user2', 'user3', 'user4', 'user5'], 'the next one moves up');
  assert.equal(keys('', false, list.slice(0, 5)).length, 5);
});

test('V118-33 the button only past five, and it says whether the list is open', () => {
  const src = readFileSync(new URL('./PeopleList.svelte', import.meta.url), 'utf8');
  assert.match(src, /\{#if people\.length > FIRST && !looking\}/);
  assert.match(src, /expanded=\{open\}/);
  assert.match(readFileSync(new URL('../../../components/Button.svelte', import.meta.url), 'utf8'), /aria-expanded=\{expanded\}/);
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
  // V118-33 It mounts anew when the list gets or loses its own scroll box, or it follows the wrong one.
  assert.match(src, /\{#key boxed\}\s*<WindowedGrid /);
});
