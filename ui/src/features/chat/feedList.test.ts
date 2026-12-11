import assert from 'node:assert/strict';
import { test } from 'node:test';

import { applyFeed, feedTail } from './feedList.ts';

const line = (id: string, channel = 'a') => ({ channel, message: { id } });
const ids = (l: readonly { message: { id: string } }[]) => l.map((x) => x.message.id);

test('V114 a feed batch makes one list and keeps the newest', () => {
  const lines = [line('1'), line('2')];
  const out = applyFeed(
    lines,
    [
      { type: 'line', line: line('3') },
      { type: 'line', line: line('4') },
      { type: 'update', line: { channel: 'a', message: { id: '2', edited: true } } },
      { type: 'remove', keys: ['a/1'] },
      { type: 'line', line: line('5') },
    ],
    3,
  );
  assert.deepEqual(ids(out), ['3', '4', '5']);
  assert.deepEqual(ids(lines), ['1', '2'], 'the list on screen is never changed');
  assert.deepEqual(ids(applyFeed([], Array.from({ length: 600 }, (_, i) => ({ type: 'line' as const, line: line(`${i}`) })), 500)).length, 500);
});

test('V114 a feed draws only its newest lines', () => {
  const lines = Array.from({ length: 500 }, (_, i) => line(`${i}`));
  const tail = feedTail(lines, 150);
  assert.equal(tail.length, 150);
  assert.equal(tail[0].message.id, '350');
  assert.equal(feedTail(lines.slice(0, 10), 150).length, 10);
});
