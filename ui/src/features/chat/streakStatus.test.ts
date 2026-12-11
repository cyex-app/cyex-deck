import assert from 'node:assert/strict';
import { test } from 'node:test';

import { announceState, streakCount, streakEarned, streakProgress, streakSuspended } from './streakStatus.ts';

const dots = (n: number) => String(n).replace(/\B(?=(\d{3})+$)/g, '.');

test('V114-06 count', () => {
  assert.equal(streakCount(5), '5 streams');
  assert.equal(streakCount(1), '1 stream');
  assert.equal(streakCount(1234, dots), '1.234 streams');
  assert.equal(streakCount(0), 'No streak yet');
});

test('V114-06 progress to the next share', () => {
  const s = { value: 8, threshold: 10, left: 2, shareable: false, shared: false };
  assert.equal(streakProgress(s), '2 more streams to your 10-stream streak');
  assert.equal(streakProgress({ ...s, value: 9, left: 1 }), '1 more stream to your 10-stream streak');
  assert.equal(streakProgress({ ...s, threshold: 1500, left: 1200 }, dots), '1.200 more streams to your 1.500-stream streak');
  assert.equal(streakProgress({ ...s, left: 0, shareable: true }), 'Ready to share');
  assert.equal(streakProgress({ ...s, left: 0, shared: true }), 'Shared');
  assert.equal(streakProgress({ ...s, left: 0 }), '');
});

test('V114-06 earned only when known', () => {
  assert.equal(streakEarned({ earned: true, value: 4 }), 'Earned this stream');
  assert.equal(streakEarned({ earned: false, value: 4 }), 'Not earned yet this stream');
  assert.equal(streakEarned({ earned: false, value: 0 }), '');
  assert.equal(streakEarned({ earned: null, value: 4 }), '');
});

test('V114-06 suspended deadline', () => {
  const when = (d: Date) => d.toISOString().slice(0, 10).replaceAll('-', '/');
  assert.equal(streakSuspended({ state: 'SUSPENDED', expiresAt: '2026-12-12T10:00:00Z' }, when), 'Paused. Save it by 2026/12/12');
  assert.equal(streakSuspended({ state: 'SUSPENDED', expiresAt: null }, when), 'Paused');
  assert.equal(streakSuspended({ state: 'SUSPENDED', expiresAt: 'soon' }, when), 'Paused');
  assert.equal(streakSuspended({ state: 'ACTIVE', expiresAt: '2026-12-12T10:00:00Z' }, when), '');
});

test('V114-06 show announcement', () => {
  const st = { shareable: true, milestoneId: 'w5' };
  const none = () => false;
  const w = (...ids: string[]) => (id: string) => ids.includes(id);
  // Banner up: nothing.
  assert.equal(announceState(st, { id: 'w5', visible: true, held: false }, w('w5')), null);
  // Waved off: by the banner's id or the status's.
  assert.equal(announceState(st, { id: 'b5', visible: false, held: false }, w('b5')), 'show');
  assert.equal(announceState(st, undefined, w('w5')), 'show');
  assert.equal(announceState({ ...st, shareable: false }, undefined, w('w5')), null);
  // Waved off while the resub banner is up: still the button (it comes back after).
  assert.equal(announceState(st, { id: 'w5', visible: false, held: true }, w('w5')), 'show');
  // Not waved off, only held: the note.
  assert.equal(announceState(st, { id: 'w5', visible: false, held: true }, none), 'waiting');
  // Nothing offered, nothing waved.
  assert.equal(announceState(st, { id: null, visible: false, held: false }, none), null);
});
