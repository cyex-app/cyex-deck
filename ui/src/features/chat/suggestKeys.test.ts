import assert from 'node:assert/strict';
import { test } from 'node:test';

import { suggestKey, type KeyInfo } from './suggestKeys.ts';

const key = (k: string, m: Partial<Omit<KeyInfo, 'key'>> = {}): KeyInfo => ({ key: k, shift: false, ctrl: false, ...m });

test('V108-N09 Up and Down move and wrap, Enter picks, Esc closes', () => {
  assert.deepEqual(suggestKey(key('ArrowDown'), 2, 3), { do: 'move', index: 0 });
  assert.deepEqual(suggestKey(key('ArrowUp'), 0, 3), { do: 'move', index: 2 });
  assert.deepEqual(suggestKey(key('Enter'), 0, 3), { do: 'pick' });
  assert.deepEqual(suggestKey(key('Escape'), 1, 3), { do: 'close' });
  assert.equal(suggestKey(key('ArrowLeft'), 0, 3), null);
});

test('V118-92 the first Tab fills in the marked one, Shift+Tab the one before', () => {
  assert.deepEqual(suggestKey(key('Tab'), 0, 3), { do: 'fill', index: 0 });
  assert.deepEqual(suggestKey(key('Tab'), 2, 3), { do: 'fill', index: 2 });
  assert.deepEqual(suggestKey(key('Tab', { shift: true }), 0, 3), { do: 'fill', index: 2 });
});

test('Enter sends for command and argument suggestions; Ctrl+Enter is never a pick', () => {
  assert.equal(suggestKey(key('Enter'), 0, 3, true), null);
  assert.equal(suggestKey(key('Enter', { ctrl: true }), 0, 3), null);
  assert.deepEqual(suggestKey(key('Tab'), 0, 3, true), { do: 'pick' });
});

test('nothing to pick from: no suggestion keys', () => {
  assert.equal(suggestKey(key('Tab'), 0, 0), null);
});
