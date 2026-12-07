import assert from 'node:assert/strict';
import { test } from 'node:test';

import { redrawLines } from './redrawLines.ts';

test('V113-25 lines draw for two frames after a size change, then skip again', () => {
  const frames: (() => void)[] = [];
  const g = globalThis as unknown as Record<string, unknown>;
  g.requestAnimationFrame = (f: () => void) => frames.push(f);
  g.cancelAnimationFrame = () => {};
  const attrs = new Set<string>();
  const root = { toggleAttribute: (n: string, on: boolean) => (on ? attrs.add(n) : attrs.delete(n)) } as unknown as HTMLElement;
  redrawLines(root);
  assert.ok(attrs.has('data-lines-all'));
  frames.shift()!();
  assert.ok(attrs.has('data-lines-all'));
  frames.shift()!();
  assert.ok(!attrs.has('data-lines-all'));
});
