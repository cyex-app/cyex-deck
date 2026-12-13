import assert from 'node:assert/strict';
import { test } from 'node:test';

import { sameName, showName } from './names.ts';

test('a case-only difference shows the display name as cased', () => {
  assert.equal(showName('xqc', 'xQc'), 'xQc');
  assert.equal(showName('xqc', 'xqc'), 'xqc');
  assert.equal(showName('XQC', 'xqc'), 'xqc');
});

test('an empty display name shows the login', () => {
  assert.equal(showName('xqc', ''), 'xqc');
  assert.equal(sameName('xqc', ''), true);
});

test('a different display name shows the login, then it in brackets', () => {
  assert.equal(showName('xiaoyou', '小有僅此一家絕無分號'), 'xiaoyou (小有僅此一家絕無分號)');
  assert.equal(showName('foo', 'Bar'), 'foo (Bar)');
  assert.equal(sameName('foo', 'Bar'), false);
});
