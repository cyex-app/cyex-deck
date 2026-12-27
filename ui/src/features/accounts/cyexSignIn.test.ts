import { test } from 'node:test';
import assert from 'node:assert/strict';

import { busyText, checkNeed, waiting } from './cyexSignIn.ts';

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

test('V119-26 a Twitch page that never came up says so', () => {
  assert.deepEqual(checkNeed({ state: 'noPage' }), { text: 'Twitch’s page didn’t open.', button: 'Try again' });
});

test('V119-26 every way a check ends has its own words', () => {
  assert.equal(checkNeed({ state: 'elsewhere' })?.text, 'That page doesn’t open in the Twitch window.');
  assert.equal(checkNeed({ state: 'noAnswer' })?.text, 'Twitch’s check ran out of time.');
  assert.equal(checkNeed({ state: 'badAnswer' })?.text, 'Twitch’s answer didn’t fit.');
  assert.equal(checkNeed({ state: 'busy', minutes: 3 }), null, 'not Twitch’s: no new login');
  assert.equal(busyText(null), 'Too many sign-ins right now. Try again in a few minutes.');
  assert.equal(busyText(1), 'Too many sign-ins right now. Try again in a minute.');
  assert.equal(busyText(12), 'Too many sign-ins right now. Try again in 12 minutes.');
  assert.equal(waiting('stuck')?.text, 'Twitch’s page doesn’t go on.');
  assert.equal(waiting('blocked')?.other, 'Use your browser instead');
});

test('V119-26 a check that waits for you says where; a hidden one says nothing', () => {
  assert.equal(waiting(null), null);
  assert.deepEqual(waiting('window'), {
    text: 'Confirm it’s you in the Twitch window that opened.',
    show: 'Show window',
    other: 'Use your browser instead',
  });
  assert.deepEqual(waiting('browser'), { text: 'Confirm it’s you in your browser.', show: 'Open again', other: 'Cancel' });
});
