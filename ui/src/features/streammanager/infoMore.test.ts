import assert from 'node:assert/strict';
import { test } from 'node:test';

import { addTag, LABELS, labelChanges, languageValue, sameList, tidyTag } from './infoMore.ts';

test('V114-16 tags lose # and symbols and stay within 25 characters', () => {
  assert.equal(tidyTag('#Speed Run!'), 'SpeedRun');
  assert.equal(tidyTag('a'.repeat(40)).length, 25);
  assert.equal(tidyTag('ひらがな'), 'ひらがな');
});

test('V114-16 a tag is added once, up to ten', () => {
  assert.deepEqual(addTag(['RPG'], 'rpg'), ['RPG']);
  assert.deepEqual(addTag(['RPG'], ' '), ['RPG']);
  assert.deepEqual(addTag(['RPG'], '#Chill'), ['RPG', 'Chill']);
  const ten = Array.from({ length: 10 }, (_, i) => `t${i}`);
  assert.equal(addTag(ten, 'more').length, 10);
});

test('V114-16 only changed labels are sent', () => {
  assert.equal(labelChanges(['Gambling'], ['Gambling']), null);
  assert.deepEqual(labelChanges(['Gambling'], ['SexualThemes']), [
    { id: 'Gambling', isEnabled: false },
    { id: 'SexualThemes', isEnabled: true },
  ]);
});

test('V114-16 the mature-game label is never written', () => {
  assert.equal(labelChanges([], ['MatureGame']), null);
  assert.equal(labelChanges(['MatureGame'], []), null);
  assert.ok(!LABELS.some((l) => l.id === 'MatureGame'));
});

test('V114-16 language falls back to other, lists compare in order', () => {
  assert.equal(languageValue('EN'), 'en');
  assert.equal(languageValue('xx'), 'other');
  assert.equal(languageValue(''), 'other');
  assert.ok(sameList(['a', 'b'], ['a', 'b']) && !sameList(['a'], ['a', 'b']));
});
