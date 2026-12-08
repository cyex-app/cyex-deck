import assert from 'node:assert/strict';
import { test } from 'node:test';

import { gateStep, oweToggle, owePlay } from './soundGate.ts';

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
