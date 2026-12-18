import assert from 'node:assert/strict';
import { test } from 'node:test';

import { asksPages } from './alsoPages.ts';

test('SG14 asked only after Sign in with Twitch in the browser, without a Twitch pages login', () => {
  assert.equal(asksPages('helix', 'browser', false, false), true);
  // The app window keeps its login in the account's profile.
  assert.equal(asksPages('helix', 'app', false, false), false);
  assert.equal(asksPages('helix', 'browser', true, false), false);
  assert.equal(asksPages('helix', 'browser', false, true), false);
  // Sign in with a code (Extra Twitch features) isn't the Twitch sign-in.
  assert.equal(asksPages('gql', 'browser', false, false), false);
});
