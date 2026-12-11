import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { ChannelCard } from '../../ipc/bindings/ChannelCard.ts';
import { recapCandidates } from './recaps.ts';

const NOW = Date.parse('2026-12-11T12:00:00Z');
const card = (id: string, lastLive: string | null, startedAt?: string): ChannelCard => ({
  id,
  login: id,
  name: id,
  avatar: null,
  stream: startedAt
    ? { title: '', viewers: 1, startedAt, rerun: false, game: null, tags: [] }
    : null,
  lastLive,
  lastGame: null,
  lastTitle: null,
});

test('V114-26 only channels that streamed this week, newest first', () => {
  const list = [
    card('old', '2026-11-30T10:00:00Z'),
    card('b', '2026-12-09T10:00:00Z'),
    card('never', null),
    card('a', '2026-12-10T10:00:00Z'),
    card('live', '2026-12-11T01:00:00Z', '2026-12-11T09:00:00Z'),
  ];
  assert.deepEqual(recapCandidates(list, NOW), ['live', 'a', 'b']);
});

test('V114-26 at most as many as asked', () => {
  const list = Array.from({ length: 50 }, (_, i) => card(`c${i}`, `2026-12-10T${String(i % 24).padStart(2, '0')}:00:00Z`));
  assert.equal(recapCandidates(list, NOW).length, 30);
  assert.equal(recapCandidates(list, NOW, 5).length, 5);
});
