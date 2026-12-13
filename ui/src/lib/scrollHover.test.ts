import assert from 'node:assert/strict';
import { test } from 'node:test';

import { pauseHover, REST_MS, type Timers } from './scrollHover.ts';

/** Timers that run only when told. */
function fakeTimers() {
  let t = 0;
  const due = new Map<number, { at: number; fn: () => void }>();
  let next = 1;
  const timers: Timers = {
    set: (fn, ms) => (due.set(next, { at: t + ms, fn }), next++),
    clear: (id) => void due.delete(id as number),
  };
  const advance = (ms: number) => {
    t += ms;
    for (const [id, x] of [...due]) if (x.at <= t) (due.delete(id), x.fn());
  };
  return { timers, advance, pending: () => due.size };
}

function area() {
  const on = new Map<string, (e?: unknown) => void>();
  const node = {
    marked: false,
    flips: 0,
    toggleAttribute(_: string, v?: boolean) {
      if (v !== node.marked) node.flips++;
      node.marked = !!v;
      return node.marked;
    },
    addEventListener: (type: string, fn: (e?: unknown) => void) => void on.set(type, fn),
    removeEventListener: (type: string) => void on.delete(type),
  };
  const fire = (type: string, e?: unknown) => on.get(type)?.(e);
  return { node, fire, on };
}

const setup = () => {
  const t = fakeTimers();
  const a = area();
  const action = pauseHover(a.node as unknown as HTMLElement, t.timers);
  return { ...t, ...a, action };
};

test('V115-S3 marked while scrolling and REST_MS after the last scroll', () => {
  const { node, fire, advance } = setup();
  fire('scroll');
  assert.equal(node.marked, true);
  advance(REST_MS - 10);
  fire('scroll');
  advance(REST_MS - 10);
  assert.equal(node.marked, true, 'each scroll starts the wait again');
  advance(10);
  assert.equal(node.marked, false);
  assert.equal(node.flips, 2, 'one attribute write each way, not one per scroll');
});

test('V115-S3 a real pointer move or a press ends it at once; a move to the same spot does not', () => {
  const { node, fire, advance, pending } = setup();
  fire('pointermove', { clientX: 10, clientY: 10 });
  fire('scroll');
  fire('pointermove', { clientX: 10, clientY: 10 });
  assert.equal(node.marked, true, "Chromium's move after a scroll");
  fire('pointermove', { clientX: 12, clientY: 10 });
  assert.equal(node.marked, false);
  assert.equal(pending(), 0);
  fire('scroll');
  fire('pointerdown');
  assert.equal(node.marked, false);
  advance(REST_MS);
  assert.equal(node.flips, 4);
});

test('V115-S3 destroy clears the mark and lets go of the area', () => {
  const { node, fire, on, action, pending } = setup();
  fire('scroll');
  action.destroy();
  assert.equal(node.marked, false);
  assert.equal(on.size, 0);
  assert.equal(pending(), 0);
});
