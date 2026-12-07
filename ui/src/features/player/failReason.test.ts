import assert from 'node:assert/strict';
import { test } from 'node:test';

import { REASON_HEADER, failReason, networkFailure } from './failReason.ts';

const OFFLINE = 'content_geoblocked_or_offline';

test('V113-17 low latency: the unread fetch Response gives the reason by its header', () => {
  const res = new Response(OFFLINE, { status: 404, headers: { [REASON_HEADER]: OFFLINE } });
  assert.equal(failReason(res), OFFLINE);
  assert.equal(networkFailure(404, failReason(res), true), 'offline');
});
test('whole segments: the XHR gives it by its text', () => {
  assert.equal(failReason({ responseText: 'Can not find channel' }), 'Can not find channel');
  assert.equal(networkFailure(404, failReason({ responseText: OFFLINE }), true), 'offline');
});
test('nothing to read is no reason', () => {
  assert.equal(failReason(null), '');
  assert.equal(failReason(new Response('x', { status: 502 })), '');
  assert.equal(failReason({ get responseText(): string { throw new Error('not text'); } }), '');
});
test('a live 404 without usher reason is network trouble; a VOD 404 is gone', () => {
  assert.equal(networkFailure(404, 'gone', true), 'network');
  assert.equal(networkFailure(404, '', false), 'offline');
});
test('geo block, subs, the rest', () => {
  assert.equal(networkFailure(403, 'content_geoblocked', true), 'geo');
  assert.equal(networkFailure(403, '', false), 'subs');
  assert.equal(networkFailure(403, '', true), 'network');
  assert.equal(networkFailure(502, 'network', true), 'network');
});
