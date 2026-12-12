import assert from 'node:assert/strict';
import { test } from 'node:test';

import { lockedOn, ruleRows, RULES } from './watchRules.ts';

test('V114-47 ticked rules come first in order, the rest after', () => {
  const rows = ruleRows(['drops', 'starred']);
  assert.deepEqual(rows.slice(0, 2).map((r) => r.rule.value), ['drops', 'starred']);
  assert.ok(rows.slice(0, 2).every((r) => r.on));
  assert.equal(rows.length, RULES.length);
  assert.ok(rows.slice(2).every((r) => !r.on));
});

test('V114-47 an unknown or repeated rule does not crash or show twice', () => {
  const rows = ruleRows(['nope', 'drops', 'drops']);
  assert.equal(rows.length, RULES.length);
  assert.equal(rows.filter((r) => r.rule.value === 'drops').length, 1);
});

test('V114-47 the last rule stays on while fill is off', () => {
  assert.equal(lockedOn(['drops'], false, 'drops'), true);
  assert.equal(lockedOn(['drops'], true, 'drops'), false);
  assert.equal(lockedOn(['drops', 'starred'], false, 'drops'), false);
  assert.equal(lockedOn(['drops'], false, 'starred'), false);
  assert.equal(lockedOn(['bogus', 'drops'], false, 'drops'), true);
});
