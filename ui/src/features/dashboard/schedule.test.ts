import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { DashSegment } from '../../ipc/bindings/DashSegment.ts';
import {
  blankForm,
  changed,
  formOf,
  formProblem,
  lengthText,
  localInstant,
  minutes,
  parseClock,
  parseDay,
  parseLength,
  toEdit,
  vacationEdit,
  whenText,
} from './schedule.ts';

const seg = (over: Partial<DashSegment> = {}): DashSegment => ({
  id: 's1',
  startTime: new Date(2026, 11, 14, 18, 0).toISOString(),
  endTime: new Date(2026, 11, 14, 22, 0).toISOString(),
  title: 'Ranked',
  canceledUntil: null,
  category: { id: '9', name: 'Just Chatting' },
  isRecurring: true,
  ...over,
});

test('V114-20 days and clock times are read strictly', () => {
  assert.deepEqual(parseDay('2026/12/14'), { y: 2026, m: 12, d: 14 });
  assert.deepEqual(parseDay('2026-1-5'), { y: 2026, m: 1, d: 5 });
  assert.equal(parseDay('2026/02/30'), null);
  assert.equal(parseDay('14/12/2026'), null);
  assert.deepEqual(parseClock('9:05'), { h: 9, min: 5 });
  assert.equal(parseClock('24:00'), null);
  assert.equal(parseClock('18:60'), null);
  assert.equal(parseClock('6pm'), null);
  assert.equal(localInstant('2026/12/14', '18:30')?.getHours(), 18);
  assert.equal(localInstant('nope', '18:30'), null);
});

test('V114-20 lengths read as hours and minutes', () => {
  assert.equal(parseLength('2h'), 120);
  assert.equal(parseLength('1h30'), 90);
  assert.equal(parseLength('1h 30m'), 90);
  assert.equal(parseLength('90m'), 90);
  assert.equal(parseLength('45'), 45);
  assert.equal(parseLength(''), null);
  assert.equal(parseLength('soon'), null);
  assert.equal(lengthText(90), '1h 30m');
  assert.equal(lengthText(120), '2h');
  assert.equal(lengthText(45), '45m');
});

test('V114-20 a segment reads as a start, an end and a length', () => {
  assert.equal(minutes(seg()), 240);
  assert.equal(minutes(seg({ endTime: null })), null);
  assert.match(whenText(seg()), /^Mon 2026\/12\/14 18:00 – 22:00 \(4h\)$/);
  assert.match(whenText(seg({ endTime: new Date(2026, 11, 15, 1, 0).toISOString() })), /– 2026\/12\/15 01:00/);
  assert.match(whenText(seg({ endTime: null })), /^Mon 2026\/12\/14 18:00$/);
});

test('V114-20 the form is checked before it is sent', () => {
  const f = { ...blankForm(new Date(2026, 11, 10)), title: 'x' };
  assert.equal(f.day, '2026/12/11');
  assert.equal(formProblem(f), null);
  assert.match(formProblem({ ...f, day: '' }) ?? '', /^Start/);
  assert.match(formProblem({ ...f, length: 'soon' }) ?? '', /^Length/);
  assert.match(formProblem({ ...f, length: '29m' }) ?? '', /30 minutes/);
  assert.match(formProblem({ ...f, length: '24h' }) ?? '', /23 hours/);
  assert.equal(formProblem({ ...f, length: '23h' }), null);
  assert.match(formProblem({ ...f, title: 'y'.repeat(141) }) ?? '', /140/);
});

test('V114-20 a new stream sends everything; a change only what moved', () => {
  const s = seg();
  const form = formOf(s);
  const mk = toEdit(form, 'Europe/Berlin', null);
  assert.equal(mk.duration, 240);
  assert.equal(mk.isRecurring, true);
  assert.equal(mk.timezone, 'Europe/Berlin');
  const same = toEdit(form, 'Europe/Berlin', s);
  assert.equal(changed(same), false);
  const longer = toEdit({ ...form, length: '5h', title: 'Ranked+' }, 'Europe/Berlin', s);
  assert.deepEqual([longer.duration, longer.title, longer.startTime, longer.timezone], [300, 'Ranked+', null, null]);
  assert.equal(changed(longer), true);
  const moved = toEdit({ ...form, clock: '19:00' }, 'Europe/Berlin', s);
  assert.equal(moved.timezone, 'Europe/Berlin');
  assert.ok(moved.startTime);
  const nocat = toEdit({ ...form, categoryId: '' }, 'Europe/Berlin', s);
  assert.equal(nocat.categoryId, '');
  assert.equal(toEdit({ ...form, recurring: false }, 'UTC', s).isRecurring, null);
});

test('V114-20 vacation runs from the first day to the end of the last', () => {
  const next = new Date(Date.now() + 5 * 86_400_000);
  const day = (d: Date) => `${d.getFullYear()}/${d.getMonth() + 1}/${d.getDate()}`;
  const later = new Date(next.getTime() + 2 * 86_400_000);
  const ok = vacationEdit(day(next), day(later), 'UTC');
  assert.ok(typeof ok === 'object');
  assert.equal((Date.parse(ok.endTime) - Date.parse(ok.startTime)) / 86_400_000 > 2.9, true);
  assert.equal(typeof vacationEdit(day(later), day(next), 'UTC'), 'string');
  assert.equal(typeof vacationEdit('x', 'y', 'UTC'), 'string');
  assert.match(vacationEdit('2020/01/01', '2020/01/05', 'UTC') as string, /over/);
});
