import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { WatchReport } from '../../ipc/stats.ts';
import type { Piece } from './counter.ts';
import { type Ctx, fit, MAX_REPORTS, merge, toReport } from './report.ts';

const ctx = (over: Partial<Ctx> = {}): Ctx => ({
  kind: 'vod',
  channel: { id: '1', login: 'xqc', name: 'xQc', avatar: null },
  category: 'Just Chatting',
  startedAt: null,
  title: null,
  vodId: '900',
  vod: null,
  clip: null,
  ...over,
});

const piece = (startMs: number, endMs: number, from: number | null, to: number | null, c: Ctx = ctx()): Piece<Ctx> => ({
  startMs,
  endMs,
  from,
  to,
  ctx: c,
  play: false,
});

test('a live stream without its start sends no media span', () => {
  // V115-ST10 Before: fromS 0 and toS the wall time, fake parts from 0.
  const r = toReport(piece(0, 60_000, null, null, ctx({ kind: 'live', vodId: null })));
  assert.equal(r.fromS, null);
  assert.equal(r.toS, null);
  assert.equal(r.uptimeS, null);
  const known = toReport(piece(0, 60_000, 100, null));
  assert.deepEqual([known.fromS, known.toS], [100, 160]);
});

/** A minute of a VOD cut at every speed change: `n` pieces of 60/n s each. */
function cuts(n: number, at = 0): WatchReport[] {
  const len = 60_000 / n;
  return Array.from({ length: n }, (_, i) => toReport(piece(at + i * len, at + (i + 1) * len, (at + i * len) / 1000, (at + (i + 1) * len) / 1000)));
}

const wall = (b: WatchReport[]) => b.reduce((n, r) => n + r.endMs - r.startMs, 0);

test('more than one call holds: merged, never dropped', () => {
  // V115-ST3 Before: Rust kept the first 64 and the rest of the window's minute was lost.
  const batch = [...cuts(50), ...cuts(50, 60_000)];
  const calls = fit(batch);
  assert.equal(calls.length, 1);
  assert.equal(wall(calls.flat()), wall(batch));
  assert.ok(calls.flat().every((r) => r.endMs - r.startMs <= 180_000));
});

test('pieces that can\'t merge go out in several calls', () => {
  // A different category every second: nothing merges.
  const batch = Array.from({ length: 150 }, (_, i) => toReport(piece(i * 1000, i * 1000 + 900, i, i + 0.9, ctx({ category: `g${i}` }))));
  const calls = fit(batch);
  assert.deepEqual(
    calls.map((c) => c.length),
    [MAX_REPORTS, MAX_REPORTS, 150 - 2 * MAX_REPORTS],
  );
  assert.equal(wall(calls.flat()), wall(batch));
});

test('merging keeps other players, seeks and stream changes apart', () => {
  const a = toReport(piece(0, 30_000, 0, 30));
  const seek = toReport(piece(30_000, 60_000, 500, 530));
  const other = toReport(piece(0, 30_000, 0, 30, ctx({ vodId: '901' })));
  const next = toReport(piece(30_000, 60_000, 30, 60));
  // A seek in between: nothing touches in media time.
  assert.equal(merge([a, other, seek, next]).length, 4);
  // Straight on: one piece, the other player's own.
  const out = merge([a, other, next]);
  assert.equal(out.length, 2);
  assert.deepEqual([out[0].startMs, out[0].endMs, out[0].fromS, out[0].toS], [0, 60_000, 0, 60]);
  // Already under the cap: sent as they are.
  assert.equal(fit([a, next])[0].length, 2);
});
