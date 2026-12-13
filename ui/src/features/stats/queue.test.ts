import assert from 'node:assert/strict';
import { test } from 'node:test';

import { MAX_RETRIES, Queue, SETTLE_MS, type Source, TICK_MS } from './queue.ts';

/** Fake clock and timers. */
function harness() {
  let now = 0;
  let next = 1;
  const timers = new Map<number, { at: number; f: () => void }>();
  const sent: string[][] = [];
  const lasts: boolean[] = [];
  const active: boolean[] = [];
  /** What a send answers (tests of failed sends). */
  const io: { reply: (() => Promise<unknown>) | null } = { reply: null };
  const q = new Queue<string>({
    now: () => now,
    setTimeout: (f, ms) => {
      const id = next++;
      timers.set(id, { at: now + ms, f });
      return id;
    },
    clearTimeout: (h) => void timers.delete(h as number),
    send: (b, last) => {
      sent.push(b);
      lasts.push(last);
      return io.reply?.();
    },
    active: (on) => void active.push(on),
  });
  const advance = (ms: number) => {
    const end = now + ms;
    for (;;) {
      const due = [...timers.entries()].filter(([, t]) => t.at <= end).sort((a, b) => a[1].at - b[1].at)[0];
      if (!due) break;
      timers.delete(due[0]);
      now = due[1].at;
      due[1].f();
    }
    now = end;
  };
  return { q, sent, lasts, io, active, timers, advance, at: () => now };
}

/** A source that yields one item per take while counting. */
function source(): Source<string> & { counting: boolean; pending: boolean; n: number } {
  return {
    counting: false,
    pending: false,
    n: 0,
    take(now: number) {
      const had = this.counting || this.pending;
      this.pending = false;
      return had ? [`p${this.n++}@${now}`] : [];
    },
  };
}

test('nothing counts: no timer at all', () => {
  const h = harness();
  const s = source();
  h.q.register(s);
  assert.equal(h.q.armed, false);
  assert.equal(h.timers.size, 0);
  h.advance(10 * TICK_MS);
  assert.deepEqual(h.sent, []);
});

test('while counting: one call a minute', () => {
  const h = harness();
  const s = source();
  h.q.register(s);
  s.counting = true;
  h.q.changed();
  h.advance(5 * TICK_MS);
  assert.equal(h.sent.length, 5);
  assert.equal(h.timers.size, 1);
});

test('counting stops: one call 5 s later, then no timer', () => {
  const h = harness();
  const s = source();
  h.q.register(s);
  s.counting = true;
  h.q.changed();
  h.advance(TICK_MS + 1000);
  assert.equal(h.sent.length, 1);
  s.counting = false;
  s.pending = true;
  h.q.changed();
  h.advance(SETTLE_MS);
  assert.equal(h.sent.length, 2);
  assert.equal(h.q.armed, false);
  h.advance(10 * TICK_MS);
  assert.equal(h.sent.length, 2);
});

test('pause and play within 5 s does not add a call', () => {
  const h = harness();
  const s = source();
  h.q.register(s);
  s.counting = true;
  h.q.changed();
  h.advance(TICK_MS + 1000); // first call at 60 s
  s.counting = false;
  s.pending = true;
  h.q.changed();
  h.advance(2000);
  s.counting = true;
  h.q.changed();
  h.advance(TICK_MS - 3000 - 1); // just before 120 s
  assert.equal(h.sent.length, 1);
  h.advance(1);
  assert.equal(h.sent.length, 2);
});

test('a closed player hands over its last pieces', () => {
  const h = harness();
  const s = source();
  const off = h.q.register(s);
  s.counting = true;
  h.q.changed();
  h.advance(20_000);
  s.counting = false;
  s.pending = true;
  off();
  h.advance(SETTLE_MS);
  assert.deepEqual(h.sent, [['p0@20000']]);
  assert.equal(h.q.armed, false);
});

test('pagehide sends at once', () => {
  const h = harness();
  const s = source();
  h.q.register(s);
  s.counting = true;
  h.q.changed();
  h.advance(30_000);
  h.q.flushNow();
  assert.deepEqual(h.sent, [['p0@30000']]);
});

test('clear drops everything and stops the timer', () => {
  const h = harness();
  const s = source();
  const off = h.q.register(s);
  s.counting = true;
  h.q.changed();
  s.counting = false;
  s.pending = true;
  off();
  h.q.clear();
  h.advance(10 * TICK_MS);
  assert.deepEqual(h.sent, []);
  assert.equal(h.q.armed, false);
});

test('active goes on with a source and off when all is sent', () => {
  const h = harness();
  const s = source();
  const off = h.q.register(s);
  s.counting = true;
  h.q.changed();
  h.advance(15_000);
  s.counting = false;
  s.pending = true;
  off();
  h.advance(SETTLE_MS);
  assert.deepEqual(h.active, [true, false]);
});

const settled = () => new Promise((r) => setImmediate(r));

test('a send Rust could not save comes back, twice at most', async () => {
  // V115-ST2 A locked file: the pieces go out again with the next send, then are let go.
  const h = harness();
  const s = source();
  const off = h.q.register(s);
  s.counting = true;
  h.q.changed();
  h.io.reply = () => Promise.reject(new Error('locked'));
  h.advance(TICK_MS);
  await settled();
  h.advance(TICK_MS);
  await settled();
  assert.deepEqual(h.sent[1], ['p0@60000', 'p1@120000']);
  h.advance(TICK_MS);
  await settled();
  assert.equal(h.sent[2].length, 1 + MAX_RETRIES);
  // That was the last try: let go, nothing grows.
  h.io.reply = () => Promise.resolve();
  h.advance(TICK_MS);
  await settled();
  assert.deepEqual(h.sent[3], ['p3@240000']);
  s.counting = false;
  off();
});

test('the last send goes even when empty, and stopping players then send at once', () => {
  // V115-ST2 A close waits for this window's last send; players torn down with it don't wait 5 s.
  const h = harness();
  const s = source();
  const off = h.q.register(s);
  h.q.flushNow({ last: true });
  assert.deepEqual([h.sent, h.lasts], [[[]], [true]]);
  s.pending = true;
  off();
  assert.deepEqual(h.sent[1], ['p0@0']);
});

test('a hidden window sends what it has, not more than once per 5 s', () => {
  const h = harness();
  const s = source();
  h.q.register(s);
  s.counting = true;
  h.q.changed();
  h.advance(20_000);
  h.q.flushNow({ minGapMs: SETTLE_MS });
  h.advance(1_000);
  h.q.flushNow({ minGapMs: SETTLE_MS });
  assert.deepEqual(h.sent, [['p0@20000']]);
});
