import { test } from 'node:test';
import assert from 'node:assert/strict';

import { checkNeed } from './cyexSignIn.ts';

test('an unfinished Twitch check asks again', () => {
  assert.equal(checkNeed({ state: 'unconfirmed' })?.text, 'Confirm it’s you on Twitch to use cyex cosmetics.');
  assert.equal(checkNeed({ state: 'unconfirmed' })?.button, 'Confirm');
});

test('another Twitch user, or an answer cyex refused: says so', () => {
  assert.equal(checkNeed({ state: 'otherUser' })?.text, 'That’s a different Twitch account.');
  assert.equal(checkNeed({ state: 'refused' })?.text, 'cyex didn’t take Twitch’s answer.');
  assert.equal(checkNeed({ state: 'refused' })?.button, 'Try again');
});

test('other states need nothing', () => {
  assert.equal(checkNeed({ state: 'offline' }), null);
});
