// V118-75 What counts as passing: the note comes only when the picture stands although it has
// data, and the sound output was found hanging twice in a row. Everything else says nothing.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

import type { Output } from '../captions/output.ts';
import { HungOutput, LOOK_AGAIN_MS, PLAYED_S, type Check } from './hungOutput.ts';
import { StallWatch } from './stallWatch.ts';

/** `answers`: what each look says, the last one from then on. */
function rig(...answers: Output[]) {
  const log: string[] = [];
  let looks = 0;
  let now = 0;
  const h = new HungOutput({
    look: async () => {
      looks++;
      return answers.length > 1 ? answers.shift()! : answers[0];
    },
    show: (on) => log.push(on ? 'note' : 'gone'),
    back: () => log.push('back'),
  });
  const stands: Omit<Check, 'now'> = { played: false, idle: false, ready: true };
  /** One check a second. */
  const run = async (seconds: number, c: Partial<Check> = {}) => {
    for (let i = 0; i < seconds; i++) {
      h.check({ ...stands, ...c, now: (now += 1000) });
      await new Promise((r) => setTimeout(r, 0));
    }
  };
  return { h, log, run, looks: () => looks, skip: (ms: number) => (now += ms) };
}

test('V118-75 a picture that stands on a hanging output says so, once', async () => {
  const x = rig('hangs');
  await x.run(3);
  assert.equal(x.looks(), 0);
  await x.run(1);
  assert.deepEqual([x.log, x.looks()], [['note'], 2]);
  await x.run(5);
  assert.deepEqual(x.log, ['note']);
});

test('V118-75 with a running output nothing shows, however long it buffers', async () => {
  const x = rig('runs');
  await x.run(60);
  assert.deepEqual(x.log, []);
  assert.ok(x.looks() <= 60_000 / LOOK_AGAIN_MS);
});

test('V118-75 a slow or a locked output is no hanging one: both looks must say so', async () => {
  for (const answers of [['hangs', 'runs'], ['hangs', 'unknown'], ['unknown']] as Output[][]) {
    const x = rig(...answers);
    await x.run(6);
    assert.deepEqual(x.log, [], answers.join());
  }
});

test('V118-75 the few frames after each jump back to live are no play', async () => {
  const x = rig('hangs');
  const w = new StallWatch();
  let pos = 37.44;
  w.rebase(pos, 0);
  for (let s = 1; s <= 8; s++) {
    if (s % 3 === 0) {
      w.seeking();
      w.seeked((pos += 6), s * 1000 - 500);
      w.time((pos += 0.067), s * 1000 - 400, false);
    }
    w.time(pos, s * 1000, false);
    await x.run(1, { played: w.take(false).clock > PLAYED_S });
  }
  assert.deepEqual(x.log, ['note']);
});

test('V118-75 playing, paused, or without data: it never even looks', async () => {
  const x = rig('hangs');
  await x.run(20, { played: true });
  await x.run(20, { idle: true });
  await x.run(20, { ready: false });
  assert.deepEqual([x.log, x.looks()], [[], 0]);
});

test('V118-75 a short stop, a hidden page or a sleeping PC starts the count over', async () => {
  const x = rig('hangs');
  for (let i = 0; i < 5; i++) {
    await x.run(2);
    await x.run(1, { played: true });
  }
  for (let i = 0; i < 5; i++) {
    await x.run(2);
    x.skip(60_000);
  }
  assert.equal(x.looks(), 0);
});

test('V118-75 hls.js starting the media over in between (paused, no data for a moment) hides nothing', async () => {
  const x = rig('hangs');
  await x.run(1);
  await x.run(2);
  await x.run(1, { ready: false, idle: true });
  assert.equal(x.looks(), 2);
  assert.deepEqual(x.log, ['note']);
});

test('V118-75 played or paused while it looks: no note', async () => {
  for (const [c, times] of [[{ played: true }, 1], [{ idle: true }, 2]] as const) {
    const x = rig('hangs');
    let answer!: (o: Output) => void;
    const h = new HungOutput({ look: () => new Promise((r) => (answer = r)), show: () => x.log.push('note'), back: () => {} });
    const s = { played: false, idle: false, ready: true };
    for (let i = 0; i <= 4; i++) h.check({ ...s, now: i * 1000 });
    for (let i = 1; i <= times; i++) h.check({ ...s, ...c, now: 4000 + i * 1000 });
    answer('hangs');
    await new Promise((r) => setTimeout(r, 0));
    assert.deepEqual(x.log, []);
  }
});

test('V118-75 the note goes when it plays or is paused; the output back: the player starts over', async () => {
  const x = rig('hangs');
  await x.run(5);
  await x.run(1, { played: true });
  assert.deepEqual(x.log, ['note', 'gone']);

  const z = rig('hangs');
  await z.run(5);
  await z.run(2, { idle: true });
  assert.deepEqual(z.log, ['note', 'gone']);

  const y = rig('hangs', 'hangs', 'hangs', 'runs');
  await y.run(14);
  assert.deepEqual(y.log, ['note']);
  await y.run(11);
  assert.deepEqual(y.log, ['note', 'gone', 'back']);
});

test('V118-75 a player that went says nothing any more', async () => {
  const x = rig('hangs');
  await x.run(3);
  x.h.check({ now: 4000, played: false, idle: false, ready: true });
  x.h.stop();
  await x.run(0);
  await new Promise((r) => setTimeout(r, 0));
  assert.deepEqual(x.log, []);
});

test('V118-75 both players show it, and the stall watchdog rests meanwhile', () => {
  for (const f of ['LivePlayer', 'VodPlayer']) {
    const src = readFileSync(new URL(`./${f}.svelte`, import.meta.url), 'utf8');
    assert.match(src, /useHungOutput\(/, f);
    assert.match(src, /\{HUNG_TEXT\}/, f);
    assert.match(src, /onclick=\{hung\.mute\}/, f);
    // A muted video only comes loose with a new element.
    assert.match(src, /\{#key `\$\{graphLost\.times\} \$\{hung\.fresh\}`\}/, f);
  }
  const engine = readFileSync(new URL('./engine.svelte.ts', import.meta.url), 'utf8');
  assert.match(engine, /const active = [^\n]*!this\.outputHangs/);
});

test('V118-89 a clip shows it too and goes on muted at its place', () => {
  const src = readFileSync(new URL('./ClipPlayer.svelte', import.meta.url), 'utf8');
  assert.match(src, /\{#key hung\.fresh\}\s+<video/);
  assert.match(src, /\{HUNG_TEXT\}/);
  assert.match(src, /onclick=\{hung\.mute\}/);
  // The new element takes the old one's time over.
  assert.match(src, /void src;\s+void hung\.fresh;\s+const v = untrack\(\(\) => video\);/);
});
