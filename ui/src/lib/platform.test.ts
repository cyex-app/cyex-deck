import assert from 'node:assert/strict';
import { test } from 'node:test';

import { has, imgDecoding, platform, steersSpeed } from './platform.ts';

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

test('L126 pictures decode async on Windows, as the engine likes on Linux', () => {
  assert.equal(imgDecoding(), 'async');
  platform.os = 'linux';
  assert.equal(imgDecoding(), 'auto');
  platform.os = 'windows';
});

test('L135 low latency steers the speed on Windows only', () => {
  assert.equal(steersSpeed(), true);
  platform.os = 'linux';
  assert.equal(steersSpeed(), false);
  platform.os = 'windows';
});

test('L134 no media device listing on Linux (no speaker choice there)', () => {
  platform.os = 'linux';
  platform.outputDevices = false;
  assert.equal(has('outputDevices'), false);
  platform.os = 'windows';
  platform.outputDevices = true;
});
