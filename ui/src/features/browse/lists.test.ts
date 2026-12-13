import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { ChannelCard } from '../../ipc/bindings/ChannelCard';
import { filterSections, matches, preview, sections, since, sortedSections, uptimeShort } from './lists.ts';

function card(login: string, viewers: number | null, startedAt = '2026-10-10T10:00:00Z', lastLive: string | null = null): ChannelCard {
  return {
    id: login,
    login,
    name: login.toUpperCase(),
    avatar: null,
    stream:
      viewers === null
        ? null
        : { title: 't', viewers, startedAt, rerun: false, game: { id: '1', slug: 'chess', name: 'Chess' }, tags: [] },
    lastLive: lastLive ?? (viewers === null ? null : startedAt),
    lastGame: null,
    lastTitle: null,
  };
}

test('sections sort live and offline and put favorites first', () => {
  const follows = [
    card('a', 10, '2026-10-10T12:00:00Z'),
    card('b', 50, '2026-10-10T08:00:00Z'),
    card('c', null, '', '2026-10-01T00:00:00Z'),
    card('d', null, '', '2026-10-09T00:00:00Z'),
    card('e', null),
  ];
  const fav = [card('c', null, '', '2026-10-01T00:00:00Z'), card('z', 5)];
  const s = sections(follows, fav, { live: 'viewers', offline: 'lastLive' });
  assert.deepEqual(s.favorites.map((c) => c.id), ['z', 'c']);
  assert.deepEqual(s.live.map((c) => c.id), ['b', 'a']);
  assert.deepEqual(s.offline.map((c) => c.id), ['d', 'e']);

  const up = sections(follows, [], { live: 'uptime', offline: 'name' });
  assert.deepEqual(up.live.map((c) => c.id), ['b', 'a']);
  assert.deepEqual(up.offline.map((c) => c.id), ['c', 'd', 'e']);
  assert.deepEqual(sections(follows, [], { live: 'name', offline: 'name' }, 'ches').live.map((c) => c.id), ['a', 'b']);
});

test('filter matches login, name and category', () => {
  assert.ok(matches(card('xqc', 1), 'XQ'));
  assert.ok(matches(card('xqc', 1), 'chess'));
  assert.ok(!matches(card('xqc', null), 'chess'));
  assert.ok(matches(card('xqc', null), '  '));
});

test('since reads like a person would say it', () => {
  const now = new Date(2026, 9, 10, 15).getTime();
  assert.equal(since(new Date(2026, 9, 10, 1).toISOString(), now), 'today');
  assert.equal(since(new Date(2026, 9, 9, 23).toISOString(), now), 'yesterday');
  assert.equal(since(new Date(2026, 9, 7, 12).toISOString(), now), '3 days ago');
  assert.equal(since(new Date(2026, 8, 20).toISOString(), now), '2 weeks ago');
  assert.equal(since(new Date(2026, 4, 1).toISOString(), now), '5 months ago');
  assert.equal(since(new Date(2023, 9, 1).toISOString(), now), '3 years ago');
  // 60 days back: never "1 months ago".
  assert.equal(since(new Date(2026, 7, 11, 12).toISOString(), now), '8 weeks ago');
  assert.equal(since(null, now), '');
});

test('previews refresh every five minutes', () => {
  assert.equal(preview('xqc', 440, 248, 600_000), 'https://static-cdn.jtvnw.net/previews-ttv/live_user_xqc-440x248.jpg?t=2');
  assert.equal(preview('xqc', 440, 248, 899_999), preview('xqc', 440, 248, 600_000));
});

test('uptime stops at minutes', () => {
  const start = '2026-10-10T10:00:00Z';
  const at = (s: number) => Date.parse(start) + s * 1000;
  assert.equal(uptimeShort(start, at(3118)), '51m');
  assert.equal(uptimeShort(start, at(3 * 3600 + 30 * 60 + 59)), '3h 30m');
  assert.equal(uptimeShort(start, at(31 * 3600)), '1d 7h');
  assert.equal(uptimeShort(start, at(20)), '1m');
  assert.equal(uptimeShort('x'), '');
});

test('V115-H4 sorting once, then filtering, gives what sorting the filtered list gave', () => {
  const follows = ['b_chess', 'Ä', 'a', 'z', 'ä', 'c_chess', '_x', 'B', '10', '9'].map((l, i) =>
    card(l, i % 3 === 0 ? null : (i * 7) % 5, `2026-10-10T1${i}:00:00Z`, `2026-10-0${(i % 9) + 1}T00:00:00Z`),
  );
  const fav = [card('fav', 3), card('fav_off', null, '', '2026-10-02T00:00:00Z')];
  for (const live of ['viewers', 'uptime', 'name'] as const) {
    for (const offline of ['lastLive', 'name'] as const) {
      const sorted = sortedSections(follows, fav, { live, offline });
      for (const q of ['', 'ches', ' B ', 'fav', 'nothing']) {
        const once = filterSections(sorted, q);
        // What it did before: filter first, then sort.
        const keep = (c: ChannelCard) => matches(c, q);
        const old = sortedSections(follows.filter(keep), fav.filter(keep), { live, offline });
        assert.deepEqual(once, old, `${live}/${offline}/${q}`);
        assert.ok(once.live.every((c) => matches(c, q)) && once.offline.every((c) => matches(c, q)));
      }
      assert.equal(filterSections(sorted, '  '), sorted, 'nothing typed: the same sections');
    }
  }
  // The collator orders names like localeCompare did.
  const byName = sortedSections(follows, [], { live: 'name', offline: 'name' });
  const want = (list: ChannelCard[]) => [...list].sort((a, b) => a.login.localeCompare(b.login)).map((c) => c.login);
  assert.deepEqual(byName.live.map((c) => c.login), want(byName.live));
  assert.deepEqual(byName.offline.map((c) => c.login), want(byName.offline));
});
