import assert from 'node:assert/strict';
import { test } from 'node:test';

import { DETAILS, linkLine, MAX_NEVER, withNever, withoutNever } from './discordText.ts';

test('the link line', () => {
  assert.equal(linkLine({ available: false, link: 'connected', paused: false }), '');
  assert.equal(linkLine({ available: true, link: 'connected', paused: true }), 'Paused');
  assert.equal(linkLine({ available: true, link: 'connected', paused: false }), 'Connected');
  assert.equal(linkLine({ available: true, link: 'notRunning', paused: false }), 'Discord isn’t running');
  assert.equal(linkLine({ available: true, link: 'off', paused: false }), '');
});

test('exactly two levels, generic first', () => {
  assert.deepEqual(
    DETAILS.map((d) => d.value),
    ['generic', 'channel'],
  );
  assert.match(DETAILS[0].preview, /Watching Twitch/);
});

test('never-share list: no repeats, lower-case logins, capped, removable', () => {
  let l = withNever([], { id: '1', login: 'XQC' });
  l = withNever(l, { id: '1', login: 'other' });
  l = withNever(l, { id: '', login: 'x' });
  assert.deepEqual(l, [{ id: '1', login: 'xqc' }]);
  assert.deepEqual(withoutNever(l, '1'), []);
  const full = Array.from({ length: MAX_NEVER }, (_, i) => ({ id: String(i), login: 'a' }));
  assert.equal(withNever(full, { id: 'new', login: 'b' }).length, MAX_NEVER);
});
