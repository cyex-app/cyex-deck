import assert from 'node:assert/strict';
import { test } from 'node:test';

import { chatPlace } from './chatPlace.ts';

const base = { shown: false, feed: false, player: true, chat: true, folded: false, popped: false, background: false };

test('V113-35 a chat that fits shows', () => {
  assert.equal(chatPlace({ ...base, shown: true }), 'shown');
});

test('V113-35 collapsing keeps the chat loaded, so its view never closes (no part)', () => {
  // The player's button or the tab menu: show.chat off, folded.
  assert.equal(chatPlace({ ...base, chat: false, folded: true }), 'kept');
  // Theatre's fold, or the mod view taking its room: show.chat still on.
  assert.equal(chatPlace({ ...base }), 'kept');
});

test('V113-35 expanding goes from kept to shown: the same view, no rejoin', () => {
  assert.deepEqual([chatPlace({ ...base, chat: false, folded: true }), chatPlace({ ...base, shown: true })], ['kept', 'shown']);
});

test('V113-35 nothing loads for a stream-only tile, a pop-out, a feed or a tab playing out of sight', () => {
  assert.equal(chatPlace({ ...base, chat: false }), 'none');
  assert.equal(chatPlace({ ...base, popped: true }), 'none');
  assert.equal(chatPlace({ ...base, background: true }), 'none');
  assert.equal(chatPlace({ ...base, feed: true, player: false }), 'none');
  assert.equal(chatPlace({ ...base, player: false }), 'none');
});

test('V113-35 the fold follows Rust: Hide chat folds, Show chat or Hide stream ends it, stream-only stays unfolded', async () => {
  const { foldAfter } = await import('./chatPlace.ts');
  assert.equal(foldAfter({ chat: true, folded: false }, { player: true, chat: false }), true);
  assert.equal(foldAfter({ chat: false, folded: true }, { player: true, chat: false }), true);
  assert.equal(foldAfter({ chat: false, folded: true }, { player: true, chat: true }), false);
  assert.equal(foldAfter({ chat: true, folded: false }, { player: false, chat: true }), false);
  assert.equal(foldAfter({ chat: false, folded: false }, { player: true, chat: false }), false);
});
