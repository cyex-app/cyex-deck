import assert from 'node:assert/strict';
import { test } from 'node:test';

import { formatUptime, signed, tone } from './uptime.ts';

const M = 60_000;
const H = 60 * M;

test('uptime boundaries', () => {
  assert.equal(formatUptime(0), '0m');
  assert.equal(formatUptime(59_999), '0m');
  assert.equal(formatUptime(12 * M), '12m');
  assert.equal(formatUptime(59 * M), '59m');
  assert.equal(formatUptime(H), '1h 00m');
  assert.equal(formatUptime(3 * H + 5 * M), '3h 05m');
  assert.equal(formatUptime(23 * H + 59 * M), '23h 59m');
  assert.equal(formatUptime(24 * H), '1d 0h');
  assert.equal(formatUptime(52 * H), '2d 4h');
  assert.equal(formatUptime(-5), '0m');
});

test('signed groups and signs', () => {
  assert.equal(signed(1250), '+1.250');
  assert.equal(signed(-500), '−500');
  assert.equal(signed(0), '0');
});

test('tone', () => {
  assert.deepEqual([tone(3), tone(0), tone(-1)], ['pos', '', 'neg']);
});
