import assert from 'node:assert/strict';
import { test } from 'node:test';

import { emoteTip, providerName } from './emotes.ts';

test('emote tooltip', () => {
  assert.equal(emoteTip({ name: 'KEKW', provider: 'seventv', uses: 1204 }), 'KEKW · 7TV · 1.204 uses');
  assert.equal(emoteTip({ name: 'Kappa', provider: 'twitch', uses: 1 }), 'Kappa · Twitch · 1 use');
  assert.equal(providerName('other'), 'other');
});
