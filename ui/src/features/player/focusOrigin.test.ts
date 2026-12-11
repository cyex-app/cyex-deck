import assert from 'node:assert/strict';
import { test } from 'node:test';

import { FocusOrigin } from './focusOrigin.ts';

test('focus origin holds the focused element weakly', () => {
  const o = new FocusOrigin();
  const field = {};
  o.focus(field);
  const held = (o as unknown as { el: unknown }).el;
  assert.ok(held instanceof WeakRef);
  assert.equal(o.byKey(field), true);
  assert.equal(o.byKey(null), false);
  o.focus(null);
  assert.equal(o.byKey(field), false);
  assert.equal(o.byKey(null), false);
});
