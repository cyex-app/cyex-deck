import assert from 'node:assert/strict';
import { test } from 'node:test';

import { nativeSizing } from './autosize.ts';

test('L26 the script stays out where the CSS does the sizing', () => {
  assert.equal(nativeSizing({ supports: (p, v) => p === 'field-sizing' && v === 'content' }), true);
  assert.equal(nativeSizing({ supports: () => false }), false);
  assert.equal(nativeSizing({}), false);
  assert.equal(nativeSizing(undefined), false);
});
