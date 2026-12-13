// Run with `npm run test:ui` (Node's built-in test runner, no extra packages).

import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { ChannelCard } from '../../ipc/bindings/ChannelCard';
import { streamRank, tileRank } from './cardRank.ts';

const card = (game: boolean, tags: string[], last: Partial<ChannelCard> = {}): ChannelCard => ({
  id: 'a',
  login: 'a',
  name: 'A',
  avatar: null,
  stream: { title: 't', viewers: 1, startedAt: '', rerun: false, game: game ? { id: '1', slug: 'c', name: 'C' } : null, tags },
  lastLive: null,
  lastGame: null,
  lastTitle: null,
  ...last,
});

test('streamRank: a category line ranks 1, tags 2 (taller), both 3 (V115-H1)', () => {
  assert.equal(streamRank(card(false, [])), 0);
  assert.equal(streamRank(card(true, [])), 1);
  assert.equal(streamRank(card(false, ['x'])), 2);
  assert.equal(streamRank(card(true, ['x', 'x'])), 3);
  assert.equal(streamRank(card(true, ['x']), { game: false }), 2, 'inside a category the line is left out');
  assert.equal(streamRank(card(true, ['x']), { tags: false }), 1, 'no tag chips without ontag');
  assert.equal(streamRank(card(true, [], { stream: null })), 0);
});

test('tileRank: last category or title 1, a next stream 2', () => {
  const off = (g: string | null, t: string | null) => card(false, [], { stream: null, lastGame: g, lastTitle: t });
  assert.equal(tileRank(off(null, null), ''), 0);
  assert.equal(tileRank(off('G', null), ''), 1);
  assert.equal(tileRank(off(null, 'T'), ''), 1);
  assert.equal(tileRank(off(null, null), 'next: 2026/12/13 20:00'), 2);
  assert.equal(tileRank(off('G', 'T'), 'next: 2026/12/13 20:00'), 3);
});
