import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

import {
  BACKOFF_MAX_MS,
  BACKOFF_MS,
  BASES,
  Breaker,
  TRIP_WINDOW_MS,
  canonicalOf,
  cdnDown,
  cdnText,
  cdnUrl,
  fallbackFor,
  hostOf,
  loadVia,
  mapUrl,
  noteLoaded,
  setSevenTvCdn,
} from './sevenTvCdn.ts';

type Row = { kind: string; in: string; sevenTv: string; lilb: string; canonical: string };
const vectors = JSON.parse(
  readFileSync(new URL('../../../crates/emotes/tests/fixtures/7tv/cdn_vectors.json', import.meta.url), 'utf8'),
) as { hosts: Record<string, string>; rows: Row[] };

const E = 'https://cdn.7tv.app/emote/01FG70GMPR00021TQRJX35KWP1/2x.webp';
const M = 'https://cdn.lilb.dev/emote/01FG70GMPR00021TQRJX35KWP1/2x.webp';

test('V116-16 T2 the shared vectors hold in the UI too', () => {
  assert.ok(vectors.rows.length >= 10);
  for (const [key, host] of Object.entries(vectors.hosts)) assert.equal(hostOf(key as 'sevenTv' | 'lilb'), host);
  for (const r of vectors.rows)
    for (const key of ['sevenTv', 'lilb'] as const) {
      assert.equal(mapUrl(BASES[key], r.in), r[key], `${r.kind} on ${key}`);
      assert.equal(canonicalOf(r[key]), r.canonical, `${r.kind} back from ${key}`);
    }
});

/** A clock the test moves. */
function clock() {
  let t = 1_000_000;
  const changes: boolean[] = [];
  const b = new Breaker(
    () => t,
    (d) => changes.push(d),
  );
  return { b, changes, go: (ms: number) => (t += ms) };
}

test('V116-16 T6 three misses within a minute skip the mirror for 5 minutes', () => {
  const { b, changes, go } = clock();
  b.miss();
  b.miss();
  assert.equal(b.down, false, 'two: still the mirror');
  b.miss();
  assert.equal(b.down, true);
  assert.deepEqual(changes, [true]);
  go(BACKOFF_MS - 1);
  assert.equal(b.down, true);
  go(1);
  assert.equal(b.down, false, 'tried again after 5 minutes');
  assert.deepEqual(changes, [true, false]);
});

test('V116-16 T6 misses spread over more than a minute never trip', () => {
  const { b, go } = clock();
  for (let i = 0; i < 20; i++) {
    b.miss();
    go(TRIP_WINDOW_MS / 2 + 1);
  }
  assert.equal(b.down, false);
});

test('V116-16 T6 a miss right after a pause pauses again, longer each time, up to 30 minutes', () => {
  const { b, go } = clock();
  b.miss();
  b.miss();
  b.miss();
  let wait = BACKOFF_MS;
  for (const want of [10, 20, 30, 30].map((m) => m * 60_000)) {
    go(wait);
    assert.equal(b.down, false);
    b.miss();
    assert.equal(b.down, true, 'one miss is enough on the trial');
    go(want - 1);
    assert.equal(b.down, true);
    go(1);
    assert.equal(b.down, false);
    wait = 0;
    assert.ok(want <= BACKOFF_MAX_MS);
  }
});

test('V116-16 T6 a mirror hit after a pause starts over at 5 minutes and three misses', () => {
  const { b, go } = clock();
  for (let i = 0; i < 3; i++) b.miss();
  go(BACKOFF_MS);
  assert.equal(b.down, false);
  b.hit();
  b.miss();
  assert.equal(b.down, false, 'back to needing three');
  b.miss();
  b.miss();
  assert.equal(b.down, true);
  go(BACKOFF_MS);
  assert.equal(b.down, false, 'five minutes again, not ten');
});

test('V116-16 T6 late answers during a pause change nothing', () => {
  const { b, changes, go } = clock();
  for (let i = 0; i < 3; i++) b.miss();
  for (let i = 0; i < 10; i++) b.miss();
  b.hit();
  go(BACKOFF_MS);
  assert.equal(b.down, false);
  assert.deepEqual(changes, [true, false]);
});

test('V116-16 T7 7TV is the default and maps nothing', () => {
  setSevenTvCdn('sevenTv', null);
  assert.equal(cdnUrl(E), E);
  assert.equal(fallbackFor(E), null);
  assert.equal(cdnText(`url("${E}")`), `url("${E}")`);
});

test('V116-16 T7 with the mirror: its URLs, one fallback to 7TV, never a third try', () => {
  setSevenTvCdn('lilb', null);
  assert.equal(cdnUrl(E), M);
  assert.equal(cdnUrl('https://cdn.betterttv.net/emote/x/2x.webp'), 'https://cdn.betterttv.net/emote/x/2x.webp');
  assert.equal(cdnText(`a:url("${E}");b:url("${E}")`), `a:url("${M}");b:url("${M}")`);
  assert.equal(fallbackFor(M), E);
  assert.equal(fallbackFor(E), null, 'no loop: 7TV failing has no fallback');
  assert.equal(fallbackFor('https://static-cdn.jtvnw.net/emoticons/v2/1/default/dark/1.0'), null);
  // An unknown choice (an old or newer file) is 7TV's own.
  setSevenTvCdn('wsrv' as 'lilb', null);
  assert.equal(cdnUrl(E), E);
  setSevenTvCdn('sevenTv', null);
});

test('V116-16 T7 a dead mirror: pictures come from 7TV and, after three, skip the mirror', async () => {
  setSevenTvCdn('lilb', null);
  const asked: string[] = [];
  const load = async (u: string) => (asked.push(u), u.startsWith(BASES.sevenTv));
  for (let i = 0; i < 3; i++) assert.equal(await loadVia(E, load), E);
  assert.deepEqual(asked, [M, E, M, E, M, E]);
  assert.equal(cdnDown(), true);
  assert.equal(cdnUrl(E), E, 'now straight to 7TV');
  asked.length = 0;
  assert.equal(await loadVia(E, load), E);
  assert.deepEqual(asked, [E], 'one request, no mirror');
  setSevenTvCdn('sevenTv', null);
  assert.equal(cdnDown(), false);
});

test('V116-16 T7 a picture neither host has is not the mirror’s fault', async () => {
  setSevenTvCdn('lilb', null);
  const asked: string[] = [];
  for (let i = 0; i < 5; i++) assert.equal(await loadVia(E, async (u) => (asked.push(u), false)), null);
  assert.equal(asked.length, 10, 'mirror then 7TV, once each');
  assert.equal(cdnDown(), false);
  noteLoaded(M, false);
  setSevenTvCdn('sevenTv', null);
});

test('V116-16 a test stand-in replaces the mirror host and maps back', () => {
  setSevenTvCdn('lilb', 'http://127.0.0.1:5321/');
  assert.equal(cdnUrl(E), 'http://127.0.0.1:5321/emote/01FG70GMPR00021TQRJX35KWP1/2x.webp');
  assert.equal(fallbackFor('http://127.0.0.1:5321/emote/01FG70GMPR00021TQRJX35KWP1/2x.webp'), E);
  setSevenTvCdn('sevenTv', null);
  assert.equal(cdnUrl(E), E);
});
