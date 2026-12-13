import assert from 'node:assert/strict';
import { test } from 'node:test';

import { isExcluded, kindCounted, measured, seen, STATS_DEFAULTS } from './rules.ts';

const on = { ...STATS_DEFAULTS, enabled: true };
const xqc = { id: '71092938', login: 'xqc', name: 'xQc' };

test('off by default: nothing is measured', () => {
  assert.equal(STATS_DEFAULTS.enabled, false);
  assert.equal(measured(STATS_DEFAULTS, 'live', xqc), false);
  assert.equal(measured(on, 'live', xqc), true);
});

test('kinds follow their switches; watch time off stops all', () => {
  assert.equal(kindCounted({ ...on, countVods: false }, 'vod'), false);
  assert.equal(kindCounted({ ...on, countVods: false }, 'live'), true);
  assert.equal(kindCounted({ ...on, countClips: false }, 'clip'), false);
  assert.equal(kindCounted({ ...on, watchTime: false }, 'live'), false);
});

test('excluded by id, or by login when there is no id', () => {
  const p = { ...on, excluded: [xqc] };
  assert.equal(measured(p, 'live', xqc), false);
  assert.equal(isExcluded(p.excluded, { id: null, login: 'XQC' }), true);
  assert.equal(isExcluded(p.excluded, { id: '1', login: 'xqc' }), false);
  assert.equal(isExcluded(p.excluded, { id: null, login: 'other' }), false);
});

test('picture in picture counts as seen with the window minimised', () => {
  // V115-ST3 Before: a hidden window hid a picture-in-picture player too.
  assert.equal(seen(true, true, true), true);
  assert.equal(seen(true, false, true), true);
  assert.equal(seen(true, true, false), false);
  assert.equal(seen(false, false, false), false);
  assert.equal(seen(false, true, false), true);
});
