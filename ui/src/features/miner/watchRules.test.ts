import assert from 'node:assert/strict';
import { test } from 'node:test';

import { listIgnored, lockedOn, reorderRules, ruleRows, RULES, setRuleOn, sourceFor, usesFollows, whyText } from './watchRules.ts';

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

test('V116-07 ticking adds at the end, unticking takes it out', () => {
  assert.deepEqual(setRuleOn(['streak', 'starred'], 'drops', true), ['streak', 'starred', 'drops']);
  assert.deepEqual(setRuleOn(['streak', 'starred'], 'streak', true), ['streak', 'starred']);
  assert.deepEqual(setRuleOn(['streak', 'starred'], 'streak', false), ['starred']);
});

test('V116-07 a drag sets the order of the shown rules; unknown ones stay after', () => {
  const order = ['streak', 'nope', 'starred'] as never[];
  assert.deepEqual(reorderRules(order, ['starred', 'streak']), ['starred', 'streak', 'nope']);
  assert.deepEqual(reorderRules(['streak', 'starred', 'drops'], ['drops', 'streak', 'starred']), ['drops', 'streak', 'starred']);
});

test('V116-08 a slot says why it is watched', () => {
  assert.equal(whyText({ rule: 'streak', badge: false }), 'Watch streaks');
  assert.equal(whyText({ rule: null, badge: false }), 'Fill empty slots');
  assert.equal(whyText({ rule: null, badge: true }), 'Earning a badge');
});

test('V116-07 Use my follows: on is your list and follows, off your list alone; the old choice still counts as on', () => {
  assert.equal(usesFollows('list'), false);
  assert.equal(usesFollows('listAndFollows'), true);
  assert.equal(usesFollows('follows'), true);
  assert.equal(sourceFor(true), 'listAndFollows');
  assert.equal(sourceFor(false), 'list');
  assert.equal(listIgnored('follows', 3), true);
  assert.equal(listIgnored('follows', 0), false);
  assert.equal(listIgnored('listAndFollows', 3), false);
});
