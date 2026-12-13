import assert from 'node:assert/strict';
import { test } from 'node:test';

import { setAppClock } from '../../lib/format.ts';
import type { WatchPiece } from '../../ipc/stats.ts';
import { dayBounds, hourMarks, stripPieces } from './strip.ts';

const at = (h: number, m = 0) => new Date(2026, 11, 13, h, m).getTime();
const piece = (s: number, e: number, category: string | null = 'Just Chatting'): WatchPiece => ({
  startMs: s,
  endMs: e,
  kind: 'live',
  channel: '1',
  login: 'xqc',
  name: 'xQc',
  category,
});

test('pieces sit at their local hour', () => {
  setAppClock('h24');
  const [p] = stripPieces('2026-12-13', [piece(at(21, 4), at(22, 40))]);
  const [from, to] = dayBounds('2026-12-13')!;
  const len = to - from;
  assert.ok(Math.abs(p.left - ((at(21, 4) - from) / len) * 100) < 1e-9);
  assert.equal(p.tip, 'xQc · Just Chatting · 21:04 to 22:40');
  // V115-ST21 The page passes how a channel shows.
  const [q] = stripPieces('2026-12-13', [piece(at(21, 4), at(22, 40))], () => 'xiaoyou (小有)');
  assert.equal(q.tip, 'xiaoyou (小有) · Just Chatting · 21:04 to 22:40');
});

test('a piece over midnight is cut at the day edge', () => {
  const [p] = stripPieces('2026-12-13', [piece(at(23), at(25))]);
  assert.ok(Math.abs(p.left + p.width - 100) < 1e-9);
  assert.deepEqual(stripPieces('2026-12-13', [piece(at(25), at(26))]), []);
});

test('no category reads "No category"', () => {
  setAppClock('h24');
  const [p] = stripPieces('2026-12-13', [piece(at(1), at(2), null)]);
  assert.match(p.tip, /No category/);
});

test('hour marks: one per hour of the day', () => {
  const marks = hourMarks('2026-12-13');
  assert.ok(marks.length >= 23 && marks.length <= 25);
  assert.equal(marks[0].left, 0);
  assert.deepEqual(hourMarks('bad'), []);
});
