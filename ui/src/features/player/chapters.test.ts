import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { Chapter } from '../../ipc/bindings/Chapter.ts';
import { setAppClock } from '../../lib/format.ts';
import { barSpan, boundaries, chapterAt, chapterMarks, chapterRows, mutedSpans, tipCentre } from './chapters.ts';

const ch = (id: string, start: number, over: Partial<Chapter> = {}): Chapter => ({ id, start, length: 0, title: id, detail: '', art: null, game: true, ...over });
const list = [ch('a', 0), ch('b', 600), ch('c', 4000)];

test('a second is in the last chapter that started by then', () => {
  assert.equal(chapterAt(list, 0)?.id, 'a');
  assert.equal(chapterAt(list, 599.9)?.id, 'a');
  assert.equal(chapterAt(list, 600)?.id, 'b');
  assert.equal(chapterAt(list, 99999)?.id, 'c');
});

test('before the first chapter, without any, or at a bad time is none', () => {
  assert.equal(chapterAt([ch('x', 30)], 10), null);
  assert.equal(chapterAt([], 10), null);
  assert.equal(chapterAt(list, Number.NaN), null);
  assert.equal(chapterAt(list, -1), null);
});

test('boundaries skip the first start and anything past the end', () => {
  assert.deepEqual(boundaries(list, 5000), [600, 4000]);
  assert.deepEqual(boundaries(list, 1000), [600]);
  assert.deepEqual(boundaries([ch('a', 0)], 1000), []);
});

test('rows carry the clock, the current mark and a seek to the start', () => {
  const seen: number[] = [];
  const rows = chapterRows([ch('a', 0, { art: 'https://x/a.jpg' }), ch('b', 3725, { detail: 'round 2' })], 3800, (t) => seen.push(t));
  assert.deepEqual(rows.map((r) => [r.time, r.text, r.current]), [['0:00', 'a', false], ['1:02:05', 'b · round 2', true]]);
  assert.equal(rows[0].art, 'https://x/a.jpg');
  assert.equal(rows[1].art, undefined);
  rows[1].seek();
  assert.deepEqual(seen, [3725]);
});

// V117-06
test('a stretch on the bar is clamped to the video and dropped when outside it', () => {
  assert.deepEqual(barSpan(250, 500, 1000), { left: 0.25, width: 0.5 });
  assert.equal(barSpan(900, 300, 1000)?.width.toFixed(6), '0.100000', 'cut at the end');
  assert.deepEqual(barSpan(-100, 200, 1000), { left: 0, width: 0.1 });
  assert.equal(barSpan(1000, 50, 1000), null);
  assert.equal(barSpan(10, 0, 1000), null);
  assert.equal(barSpan(10, 50, 0), null, 'no length known yet');
  assert.equal(barSpan(Number.NaN, 50, 1000), null);
});

test('muted parts become stretches in order, the ones past the end left out', () => {
  const parts = [
    { start: 0, length: 180 },
    { start: 1800, length: 360 },
    { start: 4000, length: 180 },
  ];
  const got = mutedSpans(parts, 3600).map((p) => [p.left, +p.width.toFixed(6)]);
  assert.deepEqual(got, [
    [0, 0.05],
    [0.5, 0.1],
  ]);
  assert.deepEqual(mutedSpans(parts, 0), []);
});

// V117-07
test('category marks skip the first chapter and say what and when', () => {
  setAppClock('h24');
  const list = [ch('a', 0, { title: 'Just Chatting' }), ch('b', 3600, { title: 'Marvel Rivals', art: 'https://x/b.jpg' }), ch('c', 9000)];
  const start = new Date(2026, 11, 19, 20, 30).toISOString();
  const m = chapterMarks(list, 5000, start);
  assert.equal(m.length, 1, 'the one past the end is left out');
  assert.deepEqual(m[0], { id: 0, t: 3600, kind: 'category', text: 'Category: Marvel Rivals', art: 'https://x/b.jpg', game: true, when: '2026/12/19 21:30' });
  assert.equal(chapterMarks(list, 10000, null)[1].when, '', 'no start, no wall clock');
  assert.deepEqual(chapterMarks([ch('a', 0)], 1000, start), []);
});

// V117-15
test('a moment that is not a game change is labelled Moment, a game change Category', () => {
  const list = [ch('a', 0), ch('b', 100, { title: 'Boss fight', game: false }), ch('c', 200, { title: 'Fortnite' })];
  const m = chapterMarks(list, 1000, null);
  assert.deepEqual(m.map((x) => [x.text, x.game]), [['Moment: Boss fight', false], ['Category: Fortnite', true]]);
});

// V117-07
test('the hover tip stays inside the bar at both ends', () => {
  assert.equal(tipCentre(500, 1000, 160), 500, 'in the middle: under the pointer');
  assert.equal(tipCentre(0, 1000, 160), 80, 'at 0 %: half the tip in');
  assert.equal(tipCentre(10, 1000, 160), 80);
  assert.equal(tipCentre(1000, 1000, 160), 920, 'at 100 %: half the tip from the end');
  assert.equal(tipCentre(990, 1000, 160), 920);
  assert.equal(tipCentre(80, 1000, 160), 80);
  assert.equal(tipCentre(100, 100, 160), 50, 'wider than the bar: centred');
  assert.equal(tipCentre(5, 0, 160), 0, 'no width yet');
});
