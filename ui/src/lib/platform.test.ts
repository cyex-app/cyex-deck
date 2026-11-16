import assert from 'node:assert/strict';
import { test } from 'node:test';

import { has, platform } from './platform.ts';

test('L4 before the flags load, everything shows', () => {
  assert.equal(platform.os, 'windows');
  assert.equal(has(undefined), true);
  assert.equal(has('tray'), true);
  assert.equal(has('globalHotkeys'), true);
});

test('L4 a flag that is off hides its feature', () => {
  const before = platform.outputDevices;
  platform.outputDevices = false;
  assert.equal(has('outputDevices'), false);
  platform.outputDevices = before;
});
