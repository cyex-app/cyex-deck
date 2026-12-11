import assert from 'node:assert/strict';
import { test } from 'node:test';

import { goalName, hypeLeft, missingText, money, percent } from './goalsLogic.ts';

test('V114-18 goals are named like the feed names them', () => {
  assert.equal(goalName('follower'), 'Follower goal');
  assert.equal(goalName('subscription_count'), 'Sub goal');
  assert.equal(goalName('new_subscription'), 'New sub goal');
  assert.equal(goalName('new_bit'), 'Bits goal');
  assert.equal(goalName('whatever'), 'Goal');
});

test('V114-18 progress stays within 0 and 100', () => {
  assert.equal(percent(40, 100), 40);
  assert.equal(percent(150, 100), 100);
  assert.equal(percent(5, 0), 0);
  assert.equal(percent(-3, 10), 0);
  assert.equal(percent(1, 3), 33);
});

test('V114-18 hype train time left', () => {
  const now = Date.parse('2026-01-01T00:00:00Z');
  assert.equal(hypeLeft('2026-01-01T00:05:00Z', now), 300);
  assert.equal(hypeLeft('2025-12-31T23:00:00Z', now), 0);
  assert.equal(hypeLeft('', now), null);
});

test('V114-18 money is whole units with dotted thousands', () => {
  assert.equal(money(1234567.4, 'USD'), '1.234.567 USD');
  assert.equal(money(12, ''), '12');
});

test('V114-18 the sign-in line names what is missing', () => {
  assert.equal(missingText([]), '');
  assert.equal(missingText(['hype']), 'The hype train needs it.');
  assert.equal(missingText(['goals']), 'Goals need it.');
  assert.equal(missingText(['goals', 'hype', 'charity']), 'Goals, the hype train and charity need it.');
});
