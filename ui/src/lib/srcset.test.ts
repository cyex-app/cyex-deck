import assert from 'node:assert/strict';
import { test } from 'node:test';

import { srcset } from './srcset.ts';

function img(owner: unknown) {
  const attrs = new Map<string, string>();
  return {
    attrs,
    ownerDocument: owner,
    setAttribute: (k: string, v: string) => void attrs.set(k, v),
    removeAttribute: (k: string) => void attrs.delete(k),
  };
}

test('srcset is set, changed and removed', () => {
  const i = img(null);
  const a = srcset(i, 'a 1x, b 2x');
  assert.equal(i.attrs.get('srcset'), 'a 1x, b 2x');
  a.update('c 1x');
  assert.equal(i.attrs.get('srcset'), 'c 1x');
  a.update(undefined);
  assert.equal(i.attrs.has('srcset'), false);
});

test("srcset waits while the image still belongs to the template's document", () => {
  const g = globalThis as Record<string, unknown>;
  const page = {};
  const frames: (() => void)[] = [];
  g.document = page;
  g.requestAnimationFrame = (f: () => void) => frames.push(f);
  g.cancelAnimationFrame = () => {};
  try {
    const i = img({});
    const a = srcset(i, 'a 1x');
    assert.equal(i.attrs.has('srcset'), false);
    a.update('b 1x');
    assert.equal(frames.length, 1);
    i.ownerDocument = page;
    frames.shift()!();
    assert.equal(i.attrs.get('srcset'), 'b 1x');
  } finally {
    delete g.document;
    delete g.requestAnimationFrame;
    delete g.cancelAnimationFrame;
  }
});
