import assert from 'node:assert/strict';
import { test } from 'node:test';

import { isVisible } from './visible.ts';

const fake = (o: object) => o as unknown as Element;

test('L23 the native check wins where it exists', () => {
  assert.equal(isVisible(fake({ checkVisibility: () => true })), true);
  assert.equal(isVisible(fake({ checkVisibility: () => false })), false);
});

test('L23 without it, a box with layout counts', () => {
  const g = globalThis as unknown as { getComputedStyle: unknown };
  const was = g.getComputedStyle;
  try {
    g.getComputedStyle = () => ({ visibility: 'visible' });
    assert.equal(isVisible(fake({ getClientRects: () => [1] })), true);
    assert.equal(isVisible(fake({ getClientRects: () => [] })), false);
    g.getComputedStyle = () => ({ visibility: 'hidden' });
    assert.equal(isVisible(fake({ getClientRects: () => [1] })), false);
  } finally {
    g.getComputedStyle = was;
  }
});
