import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { WatchPart } from '../../ipc/stats.ts';
import { barEnd, resumeAction, segments, tickAt, union } from './parts.ts';

const live = (fromS: number, toS: number): WatchPart => ({ fromS, toS, kind: 'live' });
const vod = (fromS: number, toS: number): WatchPart => ({ fromS, toS, kind: 'vod' });

test('union joins overlaps and 1 s gaps, keeps real gaps', () => {
  assert.deepEqual(union([{ from: 10, to: 20 }, { from: 0, to: 5 }, { from: 15, to: 30 }, { from: 31, to: 40 }, { from: 45, to: 50 }]), [
    { from: 0, to: 5 },
    { from: 10, to: 40 },
    { from: 45, to: 50 },
  ]);
  assert.deepEqual(union([{ from: 5, to: 5 }, { from: 9, to: 3 }]), []);
});

test('bar end is the longest of length and furthest second', () => {
  assert.equal(barEnd(100, [live(0, 150)]), 150);
  assert.equal(barEnd(200, [live(0, 150)]), 200);
  assert.equal(barEnd(0, []), 0);
});

test('segments: VOD under live, percent of the bar, tooltips', () => {
  const s = segments(1000, [live(0, 100), live(90, 200), vod(500, 750)]);
  assert.equal(s.length, 2);
  assert.equal(s[0].kind, 'vod');
  assert.equal(s[0].left, 50);
  assert.equal(s[0].width, 25);
  assert.equal(s[0].tip, 'VOD 0:08:20 to 0:12:30');
  assert.equal(s[1].kind, 'live');
  assert.equal(s[1].width, 20);
  assert.equal(s[1].tip, 'Live 0:00:00 to 0:03:20');
});

test('a short look still has a visible width; nothing to draw on an empty stream', () => {
  assert.equal(segments(36000, [live(0, 1)])[0].width, 0.4);
  assert.deepEqual(segments(0, []), []);
});

test('rewatching a part does not make it bigger', () => {
  const once = segments(100, [vod(10, 40)]);
  const twice = segments(100, [vod(10, 40), vod(10, 40), vod(20, 30)]);
  assert.deepEqual(twice, once);
});

test('tick position', () => {
  assert.equal(tickAt(200, [], { vodId: '1', atS: 50, atEnd: false }), 25);
  assert.equal(tickAt(200, [], null), null);
  assert.equal(tickAt(0, [], { vodId: '1', atS: 50, atEnd: false }), null);
});

test('resume picks continue 5 s back, again near the end, find without an id', () => {
  const c = resumeAction({ vodId: '9', atS: 9070, atEnd: false }, 20000);
  assert.deepEqual(c && c.kind === 'continue' ? [c.at, c.tip] : null, [9065, 'Opens the VOD at 2:31:05']);
  const start = resumeAction({ vodId: '9', atS: 2, atEnd: false }, 20000);
  assert.equal(start?.kind === 'continue' && start.at, 0);
  assert.equal(resumeAction({ vodId: '9', atS: 19980, atEnd: false }, 20000)?.kind, 'again');
  assert.equal(resumeAction({ vodId: '9', atS: 10, atEnd: true }, 0)?.kind, 'again');
  const f = resumeAction({ vodId: null, atS: 10, atEnd: false }, 100);
  assert.deepEqual(f && f.kind === 'find' ? [f.label, f.tip] : null, ['Find the VOD', 'The VOD isn’t known yet.']);
  assert.equal(resumeAction(null, 100), null);
});
