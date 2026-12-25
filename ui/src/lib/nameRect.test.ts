import assert from 'node:assert/strict';
import { test } from 'node:test';
import { plainRect } from './nameRect.ts';

const own = { left: 100, top: 40, right: 180, bottom: 100 };

test('V118-97 a name in a font is anchored like the text beside it', () => {
  assert.deepEqual(plainRect(own, { left: 175, top: 62, right: 180, bottom: 82 }, 10), { left: 103.4, right: 176.6, top: 58, bottom: 86 });
});

test('V118-97 with nothing beside it, or that on another line: the middle, one line high', () => {
  const mid = { left: 103.4, right: 176.6, top: 59.5, bottom: 80.5 };
  assert.deepEqual(plainRect(own, null, 10), mid);
  assert.deepEqual(plainRect(own, { left: 0, top: 120, right: 5, bottom: 140 }, 10), mid);
});
