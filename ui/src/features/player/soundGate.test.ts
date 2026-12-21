import assert from 'node:assert/strict';
import { test } from 'node:test';

import { blocks, buildsQuiet, gateStep, holds, holdsLoad, oweToggle, owePlay } from './soundGate.ts';

test('L148 back once the sound server answers again', () => {
  const a = gateStep({ state: 'ok', lost: false }, 'stalled');
  assert.deepEqual(a, { s: { state: 'stalled', lost: false }, back: false, lost: false });
  const b = gateStep(a.s, 'ok');
  assert.equal(b.back, true);
  assert.equal(b.lost, false);
  assert.equal(gateStep(b.s, 'ok').back, false);
});

test('L149 remembers it was gone until it is back', () => {
  const a = gateStep({ state: 'ok', lost: false }, 'gone');
  const b = gateStep(a.s, 'stalled');
  assert.equal(b.s.lost, true);
  assert.deepEqual(gateStep(b.s, 'ok'), { s: { state: 'ok', lost: false }, back: true, lost: true });
});

test('L148 owes the last play or pause', () => {
  assert.deepEqual(oweToggle({}, false), { play: false });
  assert.deepEqual(oweToggle({}, true), { play: true });
  assert.deepEqual(oweToggle(oweToggle({}, false), false), { play: true });
  assert.deepEqual(owePlay({ live: true }, false), { live: true, play: false });
});

test('L165 only a sink on the server waits; a quiet video loads and plays without sound', () => {
  // Built while 'ok': its sink is on the server and waits while it doesn't answer.
  assert.equal(holds('stalled', false), true);
  assert.equal(holds('full', false), true);
  assert.equal(holdsLoad('full', false), true);
  // No pipeline yet, or built while the server was full or gone: nothing waits on it.
  for (const s of ['full', 'gone'] as const) {
    assert.equal(holds(s, true), false, s);
    assert.equal(holdsLoad(s, true), false, s);
  }
  // A server that takes the connection and doesn't answer: a new sink would wait on it.
  assert.equal(holdsLoad('stalled', true), true);
  assert.equal(holds('stalled', true), false);
  // L160 Gone holds nothing; ok holds nothing.
  assert.equal(holds('gone', false), false);
  assert.equal(holdsLoad('ok', false), false);
  assert.equal(blocks('full'), true);
  assert.equal(blocks('gone'), false);
  // What a pipeline built now gets.
  assert.equal(buildsQuiet('ok'), false);
  assert.equal(buildsQuiet('full'), true);
  assert.equal(buildsQuiet('gone'), true);
});

test('L165 full counts as not answering for the gate step', () => {
  const a = gateStep({ state: 'ok', lost: false }, 'full');
  assert.deepEqual(a, { s: { state: 'full', lost: false }, back: false, lost: false });
  assert.deepEqual(gateStep(a.s, 'ok'), { s: { state: 'ok', lost: false }, back: true, lost: false });
});