import assert from 'node:assert/strict';
import { test } from 'node:test';
import { lastLive, liveTip, offlineTip } from './channelTip.ts';

const now = Date.parse('2026-12-05T12:00:00Z');

test('lastLive: words within a week, a date after', () => {
  assert.equal(lastLive('2026-12-02T12:00:00Z', now), '3 days ago');
  assert.equal(lastLive('2026-11-20T12:00:00Z', now).replace(/\D/g, '').length, 8);
  assert.equal(lastLive('nope', now), '');
});

test('offlineTip: title, when and category', () => {
  const t = offlineTip('Name', { startedAt: '2026-12-02T12:00:00Z', title: ' Chill ', game: 'Chess' }, now);
  assert.deepEqual(t, { label: 'Chill', hint: 'Last live 3 days ago · Chess' });
});

test('offlineTip: missing parts fall back', () => {
  assert.deepEqual(offlineTip('Name', undefined, now), { label: 'Name', hint: 'Offline' });
  assert.deepEqual(offlineTip('Name', null, now), { label: 'Name', hint: 'Offline. No streams yet.' });
  const t = offlineTip('Name', { startedAt: 'x', title: '', game: null }, now);
  assert.deepEqual(t, { label: 'Name', hint: 'Offline' });
});

test('liveTip: title, uptime, viewers, game', () => {
  const t = liveTip({ rerun: false, title: 'Go', game: 'Chess', viewers: 1200, startedAt: '2026-12-05T10:58:57Z' } as never, now);
  assert.equal(t.label, 'Go');
  assert.equal(t.hint, 'Live 1:01:03 · 1.200 watching · Chess');
  assert.equal(liveTip({ rerun: true, title: '', game: null, viewers: 1, startedAt: 'x' } as never, now).label, 'Live');
});
