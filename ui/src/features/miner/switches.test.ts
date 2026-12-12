import assert from 'node:assert/strict';
import { test } from 'node:test';

import { chatDefaultLabel, chatValue, defaultLabel, hasOverride, triOf, triValue, withChange } from './switches.ts';

test('three states', () => {
  assert.equal(triOf(undefined), 'default');
  assert.equal(triOf(null), 'default');
  assert.equal(triOf(true), 'on');
  assert.equal(triOf(false), 'off');
  assert.equal(triValue('default'), null);
  assert.equal(triValue('on'), true);
  assert.equal(triValue('off'), false);
  assert.equal(chatValue('default'), null);
  assert.equal(chatValue('live'), 'live');
});

test('default labels show the global', () => {
  assert.equal(defaultLabel(true), 'Default (on)');
  assert.equal(defaultLabel(false), 'Default (off)');
  assert.equal(chatDefaultLabel('never'), 'Default (never)');
});

test('override detection', () => {
  assert.equal(hasOverride(undefined), false);
  assert.equal(hasOverride({}), false);
  assert.equal(hasOverride({ raids: null, chat: null }), false);
  assert.equal(hasOverride({ drops: false }), true);
  assert.equal(hasOverride({ chat: 'always' }), true);
});

test('a change keeps the rest and sends null for default', () => {
  assert.deepEqual(withChange({ raids: true, chat: 'live' }, 'drops', false), { raids: true, drops: false, moments: null, streak: null, chat: 'live' });
  assert.deepEqual(withChange({ raids: true }, 'raids', null), { raids: null, drops: null, moments: null, streak: null, chat: null });
  assert.equal(withChange(undefined, 'chat', 'never').chat, 'never');
});
