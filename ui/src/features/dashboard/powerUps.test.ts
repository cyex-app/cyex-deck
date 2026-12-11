import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { DashPowerUp } from '../../ipc/bindings/DashPowerUp.ts';
import { blank, facts, problem, sameEdit, toEdit } from './powerUps.ts';

const up = (over: Partial<DashPowerUp> = {}): DashPowerUp => ({
  id: 'p1',
  title: 'Confetti',
  prompt: '',
  bits: 250,
  image: null,
  color: '#145AFF',
  enabled: true,
  paused: false,
  inStock: true,
  inputRequired: false,
  maxPerStream: null,
  maxPerUser: null,
  cooldownSeconds: null,
  redeemed: null,
  ...over,
});

test('V114-22 the fields are checked like Twitch checks them', () => {
  const ok = { ...blank(), title: 'Sound' };
  assert.equal(problem(ok), null);
  assert.match(problem({ ...ok, title: '  ' }) ?? '', /name/);
  assert.match(problem({ ...ok, title: 'x'.repeat(46) }) ?? '', /45/);
  assert.equal(problem({ ...ok, title: 'x'.repeat(45) }), null);
  assert.match(problem({ ...ok, bits: 9 }) ?? '', /Bits/);
  assert.match(problem({ ...ok, bits: 10_001 }) ?? '', /Bits/);
  assert.equal(problem({ ...ok, bits: 10_000 }), null);
  assert.match(problem({ ...ok, prompt: 'y'.repeat(201) }) ?? '', /200/);
  assert.match(problem({ ...ok, maxPerUser: 0 }) ?? '', /limit/);
  assert.match(problem({ ...ok, cooldownSeconds: 604_801 }) ?? '', /cooldown/);
});

test('V114-22 an edit is unchanged when only spaces differ', () => {
  const e = toEdit(up());
  assert.ok(sameEdit(e, { ...e, title: ' Confetti ' }));
  assert.ok(!sameEdit(e, { ...e, bits: 300 }));
  assert.ok(!sameEdit(e, { ...e, maxPerStream: 5 }));
});

test('V114-22 the small print lists only what is on', () => {
  assert.deepEqual(facts(up()), []);
  assert.deepEqual(facts(up({ paused: true, inputRequired: true, maxPerStream: 1000, cooldownSeconds: 300, redeemed: 12 })), [
    'Paused',
    'Viewer types a message',
    '1.000 per stream',
    '5m cooldown',
    '12 used this stream',
  ]);
});
