import assert from 'node:assert/strict';
import { test } from 'node:test';

import { MAX_TEST_CHARS, testable, verdictText } from './automodTest.ts';

test('V114-15 the answer says hold or let through', () => {
  assert.equal(verdictText(false), 'AutoMod would hold this.');
  assert.equal(verdictText(true), 'AutoMod lets this through.');
});

test('V114-15 only a message of 1 to 500 characters is asked about', () => {
  assert.equal(testable('   '), false);
  assert.equal(testable('hi'), true);
  assert.equal(testable('x'.repeat(MAX_TEST_CHARS)), true);
  assert.equal(testable('x'.repeat(MAX_TEST_CHARS + 1)), false);
});
