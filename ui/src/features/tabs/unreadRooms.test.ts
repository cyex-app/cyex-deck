import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import type { RoomUnread } from '../../ipc/bindings/RoomUnread.ts';
import { unreadAfter } from './unreadRooms.ts';

const say = (login: string, level: RoomUnread['level'], mentions = 0): RoomUnread => ({ account: '1', login, level, mentions, color: null });

test('V119-17 the last word about a chat counts, others stay', () => {
  const now = unreadAfter({}, [say('satxris', 'mention', 1), say('ape', 'message')]);
  assert.deepEqual(Object.keys(now), ['1/satxris', '1/ape']);
  // Seen while the bar was still loading: the snapshot says mentioned, what came after says seen.
  assert.deepEqual(Object.keys(unreadAfter({}, [say('satxris', 'mention', 1), say('satxris', 'seen')])), []);
  assert.deepEqual(Object.keys(unreadAfter(now, [say('satxris', 'seen')])), ['1/ape']);
});

test('V119-17 the bar listens before it asks, and Rust speaks under the chat lock', () => {
  const src = (p: string) => readFileSync(new URL(p, import.meta.url), 'utf8');
  const tabs = src('./tabs.svelte.ts');
  assert.ok(tabs.indexOf('tabsIpc.onUnread(') > 0 && tabs.indexOf('tabsIpc.onUnread(') < tabs.indexOf('tabsIpc.unread()'));
  assert.doesNotMatch(src('../../../../app/src/chat/session.rs'), /unread::emit/);
});
