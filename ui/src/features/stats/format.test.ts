import assert from 'node:assert/strict';
import { test } from 'node:test';

import { setAppClock } from '../../lib/format.ts';
import { clock, dayLabel, formatWatch, hourLabel, localDay, monthLabel, plural, rangeStart, share, shiftMonth, sinceTip, weekday } from './format.ts';

test('formatWatch: minutes, hours and minutes, grouped hours', () => {
  assert.equal(formatWatch(0), '0m');
  assert.equal(formatWatch(59), '0m');
  assert.equal(formatWatch(45 * 60), '45m');
  assert.equal(formatWatch(3599), '59m');
  assert.equal(formatWatch(3600), '1h');
  assert.equal(formatWatch(12 * 3600 + 30 * 60), '12h 30m');
  assert.equal(formatWatch(99 * 3600 + 59 * 60 + 59), '99h 59m');
  assert.equal(formatWatch(100 * 3600), '100h');
  assert.equal(formatWatch(1234 * 3600 + 1800), '1.234h');
  assert.equal(formatWatch(-5), '0m');
  assert.equal(formatWatch(Number.NaN), '-');
});

test('share rounds and keeps a sliver visible', () => {
  assert.equal(share(34, 100), '34 %');
  assert.equal(share(1, 1000), '<1 %');
  assert.equal(share(0, 100), '0 %');
  assert.equal(share(5, 0), '0 %');
  assert.equal(share(100, 100), '100 %');
});

test('clock always shows hours', () => {
  assert.equal(clock(0), '0:00:00');
  assert.equal(clock(2410), '0:40:10');
  assert.equal(clock(3720), '1:02:00');
  assert.equal(clock(9065.7), '2:31:05');
});

test('days and months', () => {
  assert.equal(dayLabel('2026-12-13'), '2026/12/13');
  assert.equal(dayLabel('bad'), 'bad');
  assert.equal(weekday('2026-12-13'), 'Sunday');
  assert.equal(weekday('2026-12-14'), 'Monday');
  assert.equal(monthLabel('2026-12'), '2026/12');
  assert.equal(shiftMonth('2026-12', 1), '2027-01');
  assert.equal(shiftMonth('2026-01', -1), '2025-12');
  assert.equal(shiftMonth('2026-05', -12), '2025-05');
  assert.equal(localDay(new Date(2026, 11, 13, 23, 59).getTime()), '2026-12-13');
  assert.equal(localDay(new Date(2026, 0, 2, 0, 0).getTime()), '2026-01-02');
});

test('ranges: 7 and 30 days include today', () => {
  const now = new Date(2026, 11, 13, 15, 0).getTime();
  assert.equal(rangeStart('today', now, null)?.getDate(), 13);
  assert.equal(rangeStart('days7', now, null)?.getDate(), 7);
  const d30 = rangeStart('days30', now, null)!;
  assert.deepEqual([d30.getMonth(), d30.getDate()], [10, 14]);
  assert.equal(rangeStart('all', now, null), null);
  setAppClock('h24');
  assert.equal(sinceTip('today', now, null), 'Since 00:00');
  assert.equal(sinceTip('days7', now, null), 'Since 2026/12/07');
  assert.equal(sinceTip('year', now, null), 'Since 2026/01/01');
  assert.equal(sinceTip('all', now, '2026-12-01'), 'Since 2026/12/01');
  assert.equal(sinceTip('all', now, null), '');
});

test('hour labels follow the time format', () => {
  setAppClock('h24');
  assert.equal(hourLabel(21), '21:00');
  assert.equal(hourLabel(0), '00:00');
  setAppClock('h12');
  assert.equal(hourLabel(21), '9:00 pm');
  setAppClock('h24');
});

test('plural groups numbers', () => {
  assert.equal(plural(1, 'use'), '1 use');
  assert.equal(plural(1204, 'use'), '1.204 uses');
  assert.equal(plural(2, 'day'), '2 days');
});
