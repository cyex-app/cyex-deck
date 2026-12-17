import assert from 'node:assert/strict';
import { test } from 'node:test';

import { onAirOf, pickOnAir, tileKind, type TileAir } from './onAir.ts';

const tile = (id: string, kind: TileAir['kind'], picture: string | null = null): TileAir => ({
  id,
  channel: { id: `c${id}`, login: `Login${id}`, name: `Name${id}` },
  picture,
  kind,
});

test('nothing playing is nothing', () => {
  assert.equal(onAirOf([], null), null);
  assert.equal(onAirOf([tile('a', null), tile('b', null)], 'a'), null);
});

test('one tile playing is named, with an https picture only', () => {
  assert.deepEqual(onAirOf([tile('a', 'live', 'https://x/p.png'), tile('b', null)], null), {
    kind: 'live',
    channel: { id: 'ca', login: 'logina', name: 'Namea', picture: 'https://x/p.png' },
  });
  assert.equal(onAirOf([tile('a', 'live', 'http://x/p.png')], null)?.channel?.picture, null);
});

test('the tile with the sound wins', () => {
  assert.equal(onAirOf([tile('a', 'live'), tile('b', 'live')], 'b')?.channel?.id, 'cb');
  assert.equal(onAirOf([tile('a', 'live'), tile('b', 'vod')], 'b')?.kind, 'vod');
});

test('several playing and none picked names nobody', () => {
  assert.deepEqual(onAirOf([tile('a', 'live'), tile('b', 'live')], null), { kind: 'live', channel: null });
  assert.deepEqual(onAirOf([tile('a', 'vod'), tile('b', 'live')], 'gone'), { kind: 'live', channel: null });
  assert.deepEqual(onAirOf([tile('a', 'vod'), tile('b', 'clip')], null), { kind: 'vod', channel: null });
});

test('an empty display name falls back to the login', () => {
  const t = tile('a', 'live');
  t.channel.name = '  ';
  assert.equal(onAirOf([t], null)?.channel?.name, 'Logina');
});

test('the shown tab wins over the held one', () => {
  const shown = { kind: 'vod' as const, channel: null };
  const held = { kind: 'live' as const, channel: null };
  assert.equal(pickOnAir(shown, held), shown);
  assert.equal(pickOnAir(null, held), held);
  assert.equal(pickOnAir(null, null), null);
});

test('tile kinds', () => {
  const base = { feed: false, player: true, page: 'stream', overlay: false, side: null, stream: { rerun: false } } as const;
  assert.equal(tileKind(base), 'live');
  assert.equal(tileKind({ ...base, stream: { rerun: true } }), 'vod');
  assert.equal(tileKind({ ...base, stream: null }), null);
  assert.equal(tileKind({ ...base, overlay: true }), 'clip');
  assert.equal(tileKind({ ...base, page: 'clip' }), 'clip');
  assert.equal(tileKind({ ...base, page: 'vod' }), 'vod');
  assert.equal(tileKind({ ...base, page: 'videos' }), null);
  assert.equal(tileKind({ ...base, feed: true }), null);
  assert.equal(tileKind({ ...base, player: false }), null);
  assert.equal(tileKind({ ...base, player: false, side: 'video' }), 'vod');
  assert.equal(tileKind({ ...base, player: false, side: 'clip' }), 'clip');
});
