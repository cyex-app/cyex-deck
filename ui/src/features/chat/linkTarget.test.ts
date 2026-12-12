import assert from 'node:assert/strict';
import { test } from 'node:test';

import { movedTo, targetText, TARGET_MAX } from './linkTarget.ts';

test('V114-42 only another host counts', () => {
  assert.equal(movedTo('https://bit.ly/x', 'https://www.example.com/a'), 'https://www.example.com/a');
  assert.equal(movedTo('https://example.com/x', 'https://www.example.com/y'), null);
  assert.equal(movedTo('https://bit.ly/x', null), null);
  assert.equal(movedTo('https://bit.ly/x', 'nonsense'), null);
});

test('V114-42 the text drops scheme, www and a lone slash, and is cut when long', () => {
  assert.equal(targetText('https://www.example.com/'), 'example.com');
  assert.equal(targetText('https://example.com/a/b?c=1'), 'example.com/a/b?c=1');
  const long = targetText(`https://example.com/${'a'.repeat(300)}`);
  assert.equal(long.length, TARGET_MAX);
  assert.ok(long.endsWith('…'));
});
