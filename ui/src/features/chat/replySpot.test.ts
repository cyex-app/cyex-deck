import assert from 'node:assert/strict';
import { test } from 'node:test';

import { replySpot } from './replySpot.ts';

const box = (left: number, top: number, right: number, bottom: number) => ({ left, top, right, bottom, height: bottom - top });
// A 1000px wide line, 24px tall; the anchor is a 0-wide, 19px tall spot on the text's row.
const line = box(0, 100, 1000, 124);
const at = (x: number, top = 102) => box(x, top, x, top + 19);
// The Pin bar: 24px wide, 8px in from the right, 9px over the line above.
const bar = box(1000 - 32, 91, 1000 - 8, 113);

test('short text: right after it', () => {
  assert.equal(replySpot(at(120), line, null), 'end');
  assert.equal(replySpot(at(120), line, bar), 'end');
});

test('text ends at the right edge: docked, never past the line', () => {
  assert.equal(replySpot(at(990), line, null), 'dock');
  // 3 gap + 24 wide must end 4px inside the line.
  assert.equal(replySpot(at(1000 - 4 - 27), line, null), 'end');
  assert.equal(replySpot(at(1000 - 4 - 26), line, null), 'dock');
});

test('a one-row message ending under the Pin bar docks beside it', () => {
  assert.equal(replySpot(at(950), line, bar), 'dock');
  // Clear of the bar on the left.
  assert.equal(replySpot(at(968 - 27), line, bar), 'end');
});

test('a lower row of a long message passes under the bar', () => {
  const tall = box(0, 100, 1000, 164);
  assert.equal(replySpot(at(950, 142), tall, bar), 'end');
});

test('an anchor with no size docks', () => {
  assert.equal(replySpot(box(0, 0, 0, 0), line, null), 'dock');
});
