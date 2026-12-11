import assert from 'node:assert/strict';
import { test } from 'node:test';

import { parseColors, validTemplate, validWebhook } from './outgoing.ts';

test('V114-38 only Discord webhook links pass', () => {
  assert.ok(validWebhook('https://discord.com/api/webhooks/123/abc-DEF_1'));
  assert.ok(validWebhook(' https://discordapp.com/api/webhooks/1/x '));
  for (const bad of ['', 'http://discord.com/api/webhooks/1/x', 'https://discord.com.evil.test/api/webhooks/1/x', 'https://discord.com/api/webhooks/a/x', 'https://discord.com/api/webhooks/1/x?wait=true', 'https://discord.com/api/webhooks/1/']) {
    assert.ok(!validWebhook(bad), bad);
  }
});

test('V114-40 a shortener address needs https and {url} after the host', () => {
  assert.ok(validTemplate('https://s.test/api?u={url}'));
  for (const bad of ['', 'http://s.test/?u={url}', 'https://s.test/', 'https://{url}', 'https://s.test/{url}{url}', 'https://s.test/ {url}']) {
    assert.ok(!validTemplate(bad), bad);
  }
});

test('V114-39 colours are read from a list or refused', () => {
  assert.deepEqual(parseColors('#FF0000, 00ff00 #abc'), ['#ff0000', '#00ff00', '#aabbcc']);
  assert.deepEqual(parseColors(''), []);
  assert.deepEqual(parseColors('#fff #FFF'), ['#ffffff']);
  assert.equal(parseColors('red'), null);
  assert.equal(parseColors('#12345'), null);
});
