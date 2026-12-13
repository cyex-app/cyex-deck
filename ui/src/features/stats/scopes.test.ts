import assert from 'node:assert/strict';
import { test } from 'node:test';

import { DELETE_SCOPES, deleteRequest } from './scopes.ts';

const now = new Date(2026, 11, 13, 15, 30).getTime();

test('delete scopes in the spec order', () => {
  assert.deepEqual(
    DELETE_SCOPES.map((s) => s.label),
    ['Last hour', 'Today', 'Last 7 days', 'Last 30 days', 'Everything'],
  );
});

test('delete requests', () => {
  assert.deepEqual(deleteRequest('all', now), { kind: 'all' });
  assert.deepEqual(deleteRequest('hour', now), { kind: 'since', ms: now - 3_600_000 });
  assert.deepEqual(deleteRequest('today', now), { kind: 'since', ms: new Date(2026, 11, 13).getTime() });
  assert.deepEqual(deleteRequest('days7', now), { kind: 'since', ms: new Date(2026, 11, 7).getTime() });
  assert.deepEqual(deleteRequest('days30', now), { kind: 'since', ms: new Date(2026, 10, 14).getTime() });
});
