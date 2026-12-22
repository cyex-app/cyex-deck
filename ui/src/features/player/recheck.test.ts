import assert from 'node:assert/strict';
import { test } from 'node:test';

import { MANIFEST_POLICY, MASTER_WAIT_MS, QUICK_TRIES, RECHECK_MS, offlineDelay, recheckDelay } from './recheck.ts';

const base = { failure: 'network', tries: QUICK_TRIES, listed: true, hidden: false };

test('waits 15 s once the quick tries are used up', () => {
  assert.equal(recheckDelay(base), RECHECK_MS);
});
test('leaves the quick tries alone', () => {
  assert.equal(recheckDelay({ ...base, tries: QUICK_TRIES - 1 }), null);
});
test('stops when the stream is no longer listed', () => {
  assert.equal(recheckDelay({ ...base, listed: false }), null);
});
test('stops while the page is hidden', () => {
  assert.equal(recheckDelay({ ...base, hidden: true }), null);
});
test('only rechecks network failures', () => {
  for (const failure of [null, 'offline', 'geo', 'subs', 'media', 'gone']) {
    assert.equal(recheckDelay({ ...base, failure }), null);
  }
});

test('V110-F83 offline rechecks back off 15, 30, 60 s and rest while hidden', () => {
  assert.equal(offlineDelay(0, false), 15_000);
  assert.equal(offlineDelay(1, false), 30_000);
  assert.equal(offlineDelay(2, false), 60_000);
  assert.equal(offlineDelay(9, false), 60_000);
  assert.equal(offlineDelay(0, true), null);
});

test('V110-F96 a failed master playlist is not asked again by hls.js itself', () => {
  const d = MANIFEST_POLICY!.default!;
  assert.equal(d.errorRetry.maxNumRetry, 0);
  assert.ok(d.timeoutRetry.maxNumRetry <= 1);
});

test('V116-19 a slow master is waited for, once', () => {
  const d = MANIFEST_POLICY!.default!;
  assert.equal(d.maxLoadTimeMs, MASTER_WAIT_MS);
  assert.ok(MASTER_WAIT_MS > 25_000, 'longer than Rust’s 25 s for token and usher');
  assert.equal(MASTER_WAIT_MS, 30_000, 'V116-21 the player waits 30 s');
  assert.equal(d.timeoutRetry.maxNumRetry, 0, 'a timeout is not asked again');
});
