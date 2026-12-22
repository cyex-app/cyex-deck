import assert from 'node:assert/strict';
import { test } from 'node:test';

import { schemeUrl } from './scheme.ts';

test('L3 each system has its form of a scheme address', () => {
  assert.equal(schemeUrl('cyexhls', 'rec/a/b.png', 'windows'), 'http://cyexhls.localhost/rec/a/b.png');
  assert.equal(schemeUrl('cyexhls', 'rec/a/b.png', 'linux'), 'cyexhls://localhost/rec/a/b.png');
  assert.equal(schemeUrl('cyexpic', '', 'linux'), 'cyexpic://localhost/');
});

test('L3 the default is this page\'s system, Windows until the flags load', () => {
  assert.equal(schemeUrl('cyexpic', 'x.webp'), 'http://cyexpic.localhost/x.webp');
});
