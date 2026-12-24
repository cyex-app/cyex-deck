import assert from 'node:assert/strict';
import { test } from 'node:test';

import { caveat, notice } from './captionText.ts';

// L1u (pass 5): while High accuracy loads the picture says so; Standard stays quiet.
test('L1u loading line only while High accuracy starts', () => {
  assert.equal(notice({ state: 'starting' }, true), 'Loading high accuracy…');
  assert.equal(notice({ state: 'starting' }, false), '');
  assert.equal(notice({ state: 'starting' }), '');
  assert.equal(notice({ state: 'listening', source: 'onDevice', spoken: 'en' }, true), '');
  assert.equal(notice({ state: 'off' }, true), '');
  assert.equal(notice({ state: 'unavailable', reason: 'noAudio' }, true), 'No audio to caption');
  assert.equal(notice({ state: 'unavailable', reason: 'failed' }, true), '');
  // V118-58
  assert.match(notice({ state: 'unavailable', reason: 'cantStart' }), /^Captions can’t start\. /);
  assert.match(notice({ state: 'unavailable', reason: 'needsRuntime' }), /Visual C\+\+ Redistributable/);
});

test('V118-65 only French comes with a warning', () => {
  assert.equal(caveat('fr'), 'French is rough: it misses many words when people talk fast.');
  for (const tag of ['en', 'es', 'auto', undefined]) assert.equal(caveat(tag), '');
});
