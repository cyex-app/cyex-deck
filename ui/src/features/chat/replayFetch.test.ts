import assert from 'node:assert/strict';
import { test } from 'node:test';

import { replayFetch } from './replayFetch.ts';

const at = (t: number, over: Partial<Parameters<typeof replayFetch>[0]> = {}) =>
  replayFetch({ t, from: 100, to: 200, loading: false, paused: false, ...over });

test('the first lines and a seek away load afresh', () => {
  assert.equal(at(0, { to: -1 }), 'fresh');
  assert.equal(at(50), 'fresh', 'seeked back before the loaded lines');
  assert.equal(at(300), 'fresh', 'seeked far ahead');
});

test('more just before the loaded lines run out, nothing in between', () => {
  assert.equal(at(150), null);
  assert.equal(at(185), 'more');
  assert.equal(at(250), 'more', 'a short seek ahead carries on');
});

// V117-05
test('folded away or already loading, nothing is fetched', () => {
  assert.equal(at(0, { to: -1, paused: true }), null);
  assert.equal(at(300, { paused: true }), null);
  assert.equal(at(185, { loading: true }), null);
});
