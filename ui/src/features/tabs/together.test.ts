import assert from 'node:assert/strict';
import { test } from 'node:test';

import {
  addLabel,
  barShows,
  closeable,
  ENDED_NOTE,
  hostTile,
  initialTicks,
  LEFT_NOTE,
  offerable,
  offerKey,
  remember,
  room,
  sessionNotes,
  type TileLike,
} from './together.ts';

const p = (id: string) => ({ id, login: `l${id}`, name: `N${id}` });
const tile = (id: string, channel: string, show = { player: true, chat: true }, feed: string | null = null): TileLike => ({
  id,
  channel: { id: channel, login: `l${channel}` },
  feed,
  show,
});

test('offers partners not in the tab, never the host or a repeat', () => {
  const tiles = [tile('t1', '1'), tile('t2', '3', { player: false, chat: true })];
  assert.deepEqual(
    offerable([p('1'), p('2'), p('3'), p('4'), p('2')], '1', tiles).map((x) => x.id),
    ['2', '4'],
  );
  // A feed tile doesn't count as the channel being there.
  assert.deepEqual(offerable([p('1'), p('9')], '1', [tile('f', '9', { player: false, chat: true }, 'Mentions')]).map((x) => x.id), ['9']);
  assert.deepEqual(offerable([p('1')], '1', tiles), []);
});

test('room in a tab stops at nine tiles', () => {
  assert.equal(room([tile('a', '1')]), 8);
  assert.equal(room(Array.from({ length: 11 }, (_, i) => tile(`t${i}`, `${i}`))), 0);
});

test('the offer key follows the session and who is in it, not their order', () => {
  assert.equal(offerKey('s', [p('2'), p('1')]), offerKey('s', [p('1'), p('2')]));
  assert.notEqual(offerKey('s', [p('1')]), offerKey('s', [p('1'), p('2')]));
  assert.notEqual(offerKey('s', [p('1')]), offerKey('t', [p('1')]));
});

test('the bar stays away once dismissed or when everyone left was left out', () => {
  const offer = [p('2'), p('3')];
  const key = offerKey('s', [p('1'), ...offer]);
  assert.equal(barShows(offer, [], undefined, key), true);
  assert.equal(barShows(offer, [], key, key), false);
  assert.equal(barShows(offer, [], 'old', key), true, 'someone joined: it comes back');
  assert.equal(barShows(offer, ['2', '3'], undefined, key), false);
  assert.equal(barShows(offer, ['2'], undefined, key), true);
  assert.equal(barShows([], [], undefined, key), false);
});

test('live partners start ticked, offline and left-out ones unticked, unknown ones ticked', () => {
  const live = (id: string) => (id === '3' ? false : id === '4' ? null : true);
  assert.deepEqual([...initialTicks([p('2'), p('3'), p('4'), p('5')], live, ['5'])], ['2', '4']);
});

test('unticked choices are kept per session and a later tick takes one back', () => {
  let r = remember({}, 's', ['2', '3', '4'], new Set(['2']));
  assert.deepEqual(r, { s: ['3', '4'] });
  r = remember(r, 's', ['3', '5'], new Set(['3']));
  assert.deepEqual(r.s, ['4', '5']);
  r = remember(r, 't', ['9'], new Set());
  assert.deepEqual(Object.keys(r), ['s', 't']);
  // Only the newest sessions stay.
  let many: Record<string, string[]> = {};
  for (let i = 0; i < 30; i++) many = remember(many, `s${i}`, ['x'], new Set());
  assert.equal(Object.keys(many).length, 20);
  assert.ok(many.s29 && !many.s0);
});

test('a session change notes the added tiles, it never closes them', () => {
  const added = ['2', '3'];
  assert.deepEqual(sessionNotes(added, 's', { session: 's', participants: [p('1'), p('2')] }), { '2': null, '3': LEFT_NOTE });
  assert.deepEqual(sessionNotes(added, 's', { session: null, participants: [] }), { '2': ENDED_NOTE, '3': ENDED_NOTE });
  assert.deepEqual(sessionNotes(added, 's', { session: 't', participants: [p('2')] }), { '2': ENDED_NOTE, '3': ENDED_NOTE }, 'a new session ends the old');
  assert.deepEqual(sessionNotes([], 's', { session: null, participants: [] }), {});
});

test('close their streams takes only the added tiles still in the tab', () => {
  const tiles = [tile('t1', '1'), tile('t2', '2'), tile('t9', '9')];
  assert.deepEqual(closeable(['2', '3'], tiles), ['t2']);
  assert.deepEqual(closeable([], tiles), []);
});

test('only one tile in a tab carries the offer', () => {
  const tiles = [tile('a', '1', { player: false, chat: true }), tile('b', '2'), tile('c', '3'), tile('d', '4', { player: true, chat: false })];
  const live = (id: string) => id !== '3';
  assert.equal(hostTile(tiles, live, () => true)?.id, 'b');
  assert.equal(hostTile(tiles, (id) => id === '3', () => true)?.id, 'c');
  assert.equal(hostTile(tiles, live, (l) => l === 'l4'), null, 'a tile without its chat shows no bar');
  assert.equal(hostTile([tile('a', '1', { player: false, chat: true })], () => true, () => true), null, 'never in a chat-only tab');
});

test('the add button counts', () => {
  assert.equal(addLabel(3), 'Add 3 streams');
  assert.equal(addLabel(1), 'Add 1 stream');
  assert.equal(addLabel(0), 'Add streams');
});
