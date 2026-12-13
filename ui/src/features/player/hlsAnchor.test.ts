import assert from 'node:assert/strict';
import { test } from 'node:test';

import { Anchor, ANCHOR_MS, type Clock, type Retirable } from './hlsAnchor.ts';

/** hls.js's worker store: one worker, counted per instance, ended with the last (1.7.3). */
class Store {
  clients = 0;
  made = 0;
  ended = 0;
  take(): void {
    if (this.clients++ === 0) this.made++;
  }
  drop(): void {
    if (--this.clients === 0) this.ended++;
  }
}

/** An instance that holds the worker from the start, as one past its first segment does. */
class Fake implements Retirable {
  calls: string[] = [];
  private readonly store: Store;
  constructor(store: Store) {
    this.store = store;
    store.take();
  }
  stopLoad() {
    this.calls.push('stopLoad');
  }
  detachMedia() {
    this.calls.push('detachMedia');
  }
  removeAllListeners() {
    this.calls.push('removeAllListeners');
  }
  destroy() {
    this.calls.push('destroy');
    this.store.drop();
  }
}

/** Timers run by hand. */
function clock() {
  let now = 0;
  const due = new Map<number, { at: number; fn: () => void }>();
  let id = 0;
  const c: Clock = {
    set: (fn, ms) => {
      due.set(++id, { at: now + ms, fn });
      return id;
    },
    clear: (t) => void due.delete(t as number),
  };
  const advance = (ms: number) => {
    now += ms;
    for (const [k, t] of [...due]) {
      if (t.at > now) continue;
      due.delete(k);
      t.fn();
    }
  };
  return { c, advance, pending: () => due.size };
}

test('V115-T1 a retired instance is stopped and detached, not destroyed yet', () => {
  const s = new Store();
  const t = clock();
  const a = new Anchor(t.c);
  const h = new Fake(s);
  a.retire(h);
  assert.deepEqual(h.calls, ['stopLoad', 'detachMedia', 'removeAllListeners']);
  assert.equal(a.kept, h);
  assert.equal(s.clients, 1);
});

test('V115-T1 a reload in place keeps the worker: no second worker is made', () => {
  const s = new Store();
  const t = clock();
  const a = new Anchor(t.c);
  a.retire(new Fake(s));
  new Fake(s);
  assert.equal(s.made, 1);
  assert.equal(s.ended, 0);
});

test('V115-T1 without the anchor the same reload ends and rebuilds the worker', () => {
  const s = new Store();
  new Fake(s).destroy();
  new Fake(s);
  assert.equal(s.made, 2);
  assert.equal(s.ended, 1);
});

test('V115-T1 kept for ANCHOR_MS, then destroyed; a player still playing keeps the worker', () => {
  const s = new Store();
  const t = clock();
  const a = new Anchor(t.c);
  const old = new Fake(s);
  a.retire(old);
  new Fake(s);
  t.advance(ANCHOR_MS - 1);
  assert.equal(a.kept, old);
  t.advance(1);
  assert.equal(a.kept, null);
  assert.equal(old.calls.at(-1), 'destroy');
  assert.equal(s.clients, 1);
  assert.equal(s.ended, 0);
  assert.equal(t.pending(), 0);
});

test('V115-T1 at most one is kept: a newer one replaces it, and the worker never ends in between', () => {
  const s = new Store();
  const t = clock();
  const a = new Anchor(t.c);
  const first = new Fake(s);
  const second = new Fake(s);
  a.retire(first);
  a.retire(second);
  assert.equal(a.kept, second);
  assert.equal(first.calls.at(-1), 'destroy');
  assert.equal(s.clients, 1);
  assert.equal(s.ended, 0);
  // The first one's timer is gone with it.
  assert.equal(t.pending(), 1);
});

test('V115-T1 nothing left once the last one is released: the worker ends as before', () => {
  const s = new Store();
  const t = clock();
  const a = new Anchor(t.c);
  a.retire(new Fake(s));
  t.advance(ANCHOR_MS);
  assert.equal(s.clients, 0);
  assert.equal(s.ended, 1);
});

test('V115-T1 release of another instance leaves the kept one', () => {
  const s = new Store();
  const t = clock();
  const a = new Anchor(t.c);
  const h = new Fake(s);
  a.retire(h);
  a.release(new Fake(s));
  assert.equal(a.kept, h);
  a.release();
  assert.equal(a.kept, null);
});

test('V115-T1 an instance that throws on the way out is destroyed at once', () => {
  const s = new Store();
  const t = clock();
  const a = new Anchor(t.c);
  const h = new Fake(s);
  h.detachMedia = () => {
    throw new Error('gone');
  };
  a.retire(h);
  assert.equal(a.kept, null);
  assert.equal(h.calls.at(-1), 'destroy');
  assert.equal(s.clients, 0);
});
