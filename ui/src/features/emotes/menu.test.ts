import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { EmoteMenu } from '../../ipc/bindings/EmoteMenu';
import type { MenuEmote } from '../../ipc/bindings/MenuEmote';
import { cellHint, cellKey, pick, runs, search, searchCapped, tierMark, twitchGroup, usable } from './menu.ts';

function e(
  provider: MenuEmote['provider'],
  id: string,
  name: string,
  locked: string | null = null,
  tier: number | null = null,
): MenuEmote {
  return {
    provider,
    id,
    name,
    locked,
    tier,
    kind: null,
    original: null,
    zeroWidth: false,
    modifier: null,
    unlisted: false,
    animated: false,
    size: null,
    owner: null,
    addedAt: null,
  };
}

const menu: EmoteMenu = {
  twitch: [{ id: 't', title: 'Here', avatar: null, emotes: [e('twitch', '1', 'xqcL'), e('twitch', '2', 'xqcLocked', 'Tier 2')] }],
  twitchNote: null,
  seventv: [{ id: 's', title: 'Channel', avatar: null, emotes: [e('seventv', 'a', 'LUL'), e('seventv', 'b', 'xLULx')] }],
  bttv: [],
  ffz: [],
  cyextv: [],
};

test('search ranks prefix, then contains, locked last', () => {
  assert.deepEqual(
    search(menu, 'xq').map((m) => m.name),
    ['xqcL', 'xqcLocked'],
  );
  assert.deepEqual(
    search(menu, 'lul').map((m) => m.name),
    ['LUL', 'xLULx'],
  );
});

test('favorites only show when usable here', () => {
  const have = usable(menu);
  const favs = pick(
    [
      { source: 'seventv', id: 'b', name: 'xLULx' },
      { source: 'twitch', id: '2', name: 'xqcLocked' },
      { source: 'ffz', id: '9', name: 'gone' },
    ],
    have,
  );
  assert.deepEqual(
    favs.map((m) => m.name),
    ['xLULx'],
  );
});

const aliased: EmoteMenu = {
  twitch: [],
  twitchNote: null,
  seventv: [
    { id: 's', title: 'Channel', avatar: null, emotes: [e('seventv', 'A', 'uncPls'), e('seventv', 'A', 'Oldheaddance')] },
  ],
  bttv: [],
  ffz: [],
  cyextv: [],
};

test('V105-04 cellKey differs for one emote under two names', () => {
  assert.notEqual(cellKey(e('seventv', 'A', 'uncPls')), cellKey(e('seventv', 'A', 'Oldheaddance')));
});

test('V105-04 both aliases can be found', () => {
  assert.deepEqual(search(aliased, 'pls').map((m) => m.name), ['uncPls']);
  assert.deepEqual(search(aliased, 'old').map((m) => m.name), ['Oldheaddance']);
});

test('V105-04 usable keeps one entry per emote id', () => {
  const u = usable(aliased);
  assert.equal(u.size, 1);
  assert.ok(u.has('seventv:A'));
});

test('1.40 tier marks: T2 and T3 on Twitch sub emotes, none for tier 1', () => {
  assert.equal(tierMark(e('twitch', '1', 'a', null, 1)), null);
  assert.equal(tierMark(e('twitch', '2', 'b', null, 2)), 'T2');
  assert.equal(tierMark(e('twitch', '3', 'c', 'Tier 3 sub', 3)), 'T3');
  assert.equal(tierMark(e('seventv', '4', 'd', null, 2)), null);
  assert.equal(tierMark(e('twitch', '5', 'e')), null);
});

test('E5 hints: locked says why, then the tier, then the provider', () => {
  assert.equal(cellHint(e('twitch', '3', 'c', 'Tier 3 sub', 3)), 'Tier 3 sub');
  assert.equal(cellHint(e('twitch', '2', 'b', null, 2)), 'Tier 2 emote');
  assert.equal(cellHint(e('twitch', '1', 'a', null, 1)), 'Twitch');
  assert.equal(cellHint(e('bttv', 'x', 'y')), 'BTTV');
});

test('E5 locked emotes are never usable, so favorites and most used skip them', () => {
  const m: EmoteMenu = {
    twitch: [{ id: 't', title: 'Here', avatar: null, emotes: [e('twitch', '9', 'own', null, 2), e('twitch', '8', 'shut', 'Tier 3 sub', 3)] }],
    twitchNote: null,
    seventv: [],
    bttv: [],
    ffz: [],
    cyextv: [],
  };
  const have = usable(m);
  assert.deepEqual([...have.keys()], ['twitch:9']);
  assert.deepEqual(pick([{ source: 'twitch', id: '8', name: 'shut' }], have), []);
});

test('V107-My search groups by platform, ranked inside each, empty ones dropped', () => {
  const g = searchCapped(menu, 'l').groups;
  assert.deepEqual(g.map((x) => x.tab), ['twitch', 'seventv']);
  assert.deepEqual(g[1].emotes.map((m) => m.name), ['LUL', 'xLULx']);
  assert.equal(searchCapped(menu, 'l', 2).groups.reduce((n, x) => n + x.emotes.length, 0), 2);
});

test('V107-H7 the "Showing 200" hint only when matches were cut', () => {
  const total = searchCapped(menu, 'l', 100).groups.reduce((n, x) => n + x.emotes.length, 0);
  assert.ok(total >= 3);
  assert.equal(searchCapped(menu, 'l', total).cut, false);
  assert.equal(searchCapped(menu, 'l', total + 5).cut, false);
  const c = searchCapped(menu, 'l', total - 1);
  assert.equal(c.cut, true);
  assert.equal(c.groups.reduce((n, x) => n + x.emotes.length, 0), total - 1);
});

// V114-33
test('a Twitch section is split by kind and tier, in a fixed order', () => {
  const k = (id: string, kind: MenuEmote['kind'], tier: number | null = null) => ({ ...e('twitch', id, id, null, tier), kind });
  const list = [k('b', 'bits'), k('f', 'follower'), k('t2', 'subscription', 2), k('t1', 'subscription', 1), k('h', 'hypeTrain'), k('o', 'other'), k('g', 'global')];
  const r = runs('twitch', list);
  assert.deepEqual(
    r.map((x) => x.heading),
    ['Global', 'Tier 1', 'Tier 2', 'Follower', 'Bits', 'Hype Train', 'Other'],
  );
  assert.equal(r.flatMap((x) => x.emotes).length, list.length);
  assert.equal(twitchGroup(k('x', 'subscription')), 'Subscriber');
  assert.equal(twitchGroup(k('x', null)), 'Other');
});

test('a section with one kind gets no heading', () => {
  const k = (id: string) => ({ ...e('twitch', id, id), kind: 'global' as const });
  assert.deepEqual(runs('twitch', [k('a'), k('b')]), [{ heading: null, emotes: [k('a'), k('b')] }]);
  assert.equal(runs('bttv', [e('bttv', 'a', 'a')]).length, 1);
});

test('7TV lists zero-width emotes first under their own heading', () => {
  const z = { ...e('seventv', 'z', 'z'), zeroWidth: true };
  const n = e('seventv', 'n', 'n');
  const r = runs('seventv', [n, z]);
  assert.deepEqual(
    r.map((x) => [x.heading, x.emotes.map((m) => m.id)]),
    [
      ['Zero-width', ['z']],
      ['Emotes', ['n']],
    ],
  );
  assert.equal(runs('seventv', [n])[0].heading, null);
  assert.equal(runs('seventv', [z])[0].heading, null);
});
