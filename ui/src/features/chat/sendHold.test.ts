import assert from 'node:assert/strict';
import { test } from 'node:test';

import { RAMP_MS, REPEAT_MS, SendHold } from './sendHold.ts';

/** A fake clock and Rust's pacer: sends get turns `gap` apart. The keydown's own send is done
 *  once queued; a repeat once written at its turn, unless its hold ended first (then dropped). */
function rig(gap = 1100) {
  let turn = 0;
  const take = () => {
    const slot = Math.max(now, turn);
    turn = slot + gap;
    return slot;
  };
  let now = 0;
  let timers: { at: number; fn: () => void; live: boolean }[] = [];
  const log: string[] = [];
  let ready = true;
  let failNext = false;
  let ended = new Set<number>();
  let nextId = 1;
  const flush = () => new Promise<void>((r) => setImmediate(r));
  const later = (ms: number, fn: () => void) => {
    const t = { at: now + ms, fn, live: true };
    timers.push(t);
    return () => (t.live = false);
  };
  const hold = new SendHold({
    send: (id, first) => {
      if (first) {
        log.push(`send first @${take()}`);
        return Promise.resolve(true);
      }
      const asked = now;
      return new Promise((resolve) =>
        later(take() - now, () => {
          if (ended.has(id)) return resolve(true); // dropped quietly: Ok in Rust
          if (failNext) {
            failNext = false;
            log.push(`fail @${now}`);
            return resolve(false);
          }
          log.push(`send @${now} (asked @${asked})`);
          resolve(true);
        }),
      );
    },
    sendLast: () => log.push(`last @${now}`),
    clear: () => log.push(`clear @${now}`),
    end: (id) => {
      ended.add(id);
      log.push(`end @${now}`);
    },
    ready: () => ready,
    now: () => now,
    later,
    newId: () => nextId++,
  });
  /** Moves the clock, running timers (and the promises they settle) in order. */
  async function advance(ms: number) {
    const until = now + ms;
    await flush();
    for (;;) {
      const due = timers.filter((t) => t.live && t.at <= until).sort((a, b) => a.at - b.at)[0];
      if (!due) break;
      due.live = false;
      now = due.at;
      due.fn();
      await flush();
      await flush();
    }
    now = until;
    timers = timers.filter((t) => t.live);
  }
  return {
    hold,
    log,
    advance,
    get now() {
      return now;
    },
    notReady: () => (ready = false),
    failNext: () => (failNext = true),
    reset: () => (ended = new Set()),
  };
}

const sends = (log: string[]) => log.filter((l) => l.startsWith('send')).length;

test('the first Enter sends at once; repeats follow the pacer, not key repeat', async () => {
  const r = rig();
  assert.equal(r.hold.enterDown(true, false), true);
  await r.advance(0);
  assert.deepEqual(r.log, ['send first @0']);
  // Key-repeat events (~30 a second) send nothing of their own.
  for (let i = 0; i < 90; i++) assert.equal(r.hold.enterDown(true, true), true);
  await r.advance(3000);
  // One repeat at a time, each once the last went out: 1100, 2200 (3300 still waiting).
  assert.equal(sends(r.log), 3);
  assert.ok(r.log.includes('send @1100 (asked @500)'));
  assert.ok(r.log.includes('send @2200 (asked @1100)'));
});

test('Enter up stops at once and drops the repeat waiting for its turn', async () => {
  const r = rig();
  r.hold.enterDown(true, false);
  await r.advance(1500);
  assert.equal(sends(r.log), 2);
  r.hold.enterUp();
  assert.ok(r.log.includes('end @1500'));
  await r.advance(10_000);
  assert.equal(sends(r.log), 2, 'nothing after the release');
  // Enter again (no Ctrl): the box's normal Enter, not the hold's.
  assert.equal(r.hold.enterDown(false, false), false);
});

test('a quick tap sends once and never takes it back', async () => {
  const r = rig();
  r.hold.enterDown(true, false);
  r.hold.enterUp();
  await r.advance(5000);
  assert.equal(sends(r.log), 1);
});

test('Ctrl up while a repeat waits: that one is the last, then the box clears', async () => {
  const r = rig();
  r.hold.enterDown(true, false);
  await r.advance(500);
  r.hold.ctrlUp();
  // Enter still down: its repeats do nothing, not even a newline or a plain send.
  assert.equal(r.hold.enterDown(false, true), true);
  r.hold.enterUp();
  await r.advance(5000);
  assert.deepEqual(r.log, ['send first @0', 'send @1100 (asked @500)', 'clear @1100']);
});

test('Ctrl up between sends: one plain send that clears the box', async () => {
  const r = rig(0);
  r.hold.enterDown(true, false);
  await r.advance(100);
  // Mods: no pacer wait, so the hold waits RAMP_MS itself.
  assert.equal(sends(r.log), 1);
  r.hold.ctrlUp();
  await r.advance(5000);
  assert.deepEqual(r.log, ['send first @0', 'last @100']);
});

test('V117-24 without a pacer wait: a ramp, then key-repeat speed', async () => {
  const r = rig(0);
  r.hold.enterDown(true, false);
  await r.advance(RAMP_MS - 1);
  assert.equal(sends(r.log), 1, 'nothing more during the ramp');
  await r.advance(1 + REPEAT_MS * 3);
  assert.equal(sends(r.log), 5);
  await r.advance(1000 - (RAMP_MS + REPEAT_MS * 3));
  assert.ok(sends(r.log) >= 6, `fast after the ramp: ${sends(r.log)}`);
});

test('V117-31 after the ramp at most 10 lines a second, as Chatterino sends for mods', async () => {
  assert.equal(REPEAT_MS, 100);
  const r = rig(0);
  r.hold.enterDown(true, false);
  await r.advance(RAMP_MS + 1000);
  // The keydown's line, then one at the end of the ramp and one every 100 ms after it.
  assert.ok(sends(r.log) <= 12, `no faster than 10 a second: ${sends(r.log)}`);
});

test('V117-24 at full speed, Enter up stops it at once', async () => {
  const r = rig(0);
  r.hold.enterDown(true, false);
  await r.advance(1000);
  const n = sends(r.log);
  r.hold.enterUp();
  await r.advance(5000);
  assert.equal(sends(r.log), n);
});

test('Ctrl seen up on a repeat (its keyup went elsewhere) counts as Ctrl up', async () => {
  const r = rig();
  r.hold.enterDown(true, false);
  await r.advance(500);
  assert.equal(r.hold.enterDown(false, true), true);
  await r.advance(2000);
  assert.ok(r.log.includes('clear @1100'));
  assert.equal(sends(r.log), 2);
});

test('blur or another chat ends it like Enter up', async () => {
  const r = rig();
  r.hold.enterDown(true, false);
  await r.advance(300);
  r.hold.stop();
  await r.advance(5000);
  assert.equal(sends(r.log), 1);
  assert.ok(r.log.includes('end @300'));
  // Keys still down after coming back: a repeat starts nothing.
  assert.equal(r.hold.enterDown(true, true), true);
  await r.advance(5000);
  assert.equal(sends(r.log), 1);
});

test('an error ends it; repeats until Enter up do nothing', async () => {
  const r = rig();
  r.failNext();
  r.hold.enterDown(true, false);
  await r.advance(5000);
  assert.deepEqual(r.log.slice(0, 2), ['send first @0', 'fail @1100']);
  assert.equal(r.hold.enterDown(true, true), true);
  await r.advance(5000);
  assert.equal(sends(r.log), 1);
  r.hold.enterUp();
  // A new press starts a new hold.
  r.hold.enterDown(true, false);
  await r.advance(0);
  assert.equal(sends(r.log), 2);
});

test('an empty box or a room that stops taking sends ends it', async () => {
  const r = rig();
  r.hold.enterDown(true, false);
  await r.advance(1200);
  r.notReady();
  await r.advance(5000);
  // The repeat already waiting (asked @1100) goes; none after it.
  assert.equal(sends(r.log), 3);
  // Nothing to send: Ctrl+Enter isn't the hold's.
  r.hold.enterUp();
  assert.equal(r.hold.enterDown(true, false), false);
});

test('no hold while something else owns Enter', () => {
  const r = rig();
  assert.equal(r.hold.enterDown(true, false, false), false);
  assert.equal(r.hold.holding, false);
});
