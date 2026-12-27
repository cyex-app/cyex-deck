import assert from 'node:assert/strict';
import { test } from 'node:test';

import { applyFeed, feedTail } from './feedList.ts';

const line = (id: string, channel = 'a') => ({ channel, message: { id, ts: Number(id) } });
const ids = (l: readonly { message: { id: string } }[]) => l.map((x) => x.message.id);

test('V114 a feed batch makes one list and keeps the newest', () => {
  const lines = [line('1'), line('2')];
  const out = applyFeed(
    lines,
    [
      { type: 'line', line: line('3') },
      { type: 'line', line: line('4') },
      { type: 'update', line: { channel: 'a', message: { id: '2', ts: 2, edited: true } } },
      { type: 'remove', keys: ['a/1'] },
      { type: 'line', line: line('5') },
    ],
    3,
  );
  assert.deepEqual(ids(out), ['3', '4', '5']);
  assert.deepEqual(ids(lines), ['1', '2'], 'the list on screen is never changed');
  assert.deepEqual(ids(applyFeed([], Array.from({ length: 600 }, (_, i) => ({ type: 'line' as const, line: line(`${i}`) })), 500)).length, 500);
});

test('V119-25 history lines go in by time, whatever came first', () => {
  const add = (...l: ReturnType<typeof line>[]) => l.map((x) => ({ type: 'line' as const, line: x }));
  const live = applyFeed([], add(line('50'), line('60')), 500);
  const out = applyFeed(live, add(line('30'), line('40', 'b'), line('10'), line('55'), line('70')), 500);
  assert.deepEqual(ids(out), ['10', '30', '40', '50', '55', '60', '70']);
  assert.deepEqual(ids(applyFeed(out, add(line('5'), line('65')), 7)), ['30', '40', '50', '55', '60', '65', '70'], 'the oldest go');
  const same = { channel: 'b', message: { id: 'x', ts: 60 } };
  assert.deepEqual(ids(applyFeed(live, add(same), 500)), ['50', '60', 'x'], 'the same moment: after it');
});

test('V114 a feed draws only its newest lines', () => {
  const lines = Array.from({ length: 500 }, (_, i) => line(`${i}`));
  const tail = feedTail(lines, 150);
  assert.equal(tail.length, 150);
  assert.equal(tail[0].message.id, '350');
  assert.equal(feedTail(lines.slice(0, 10), 150).length, 10);
});
