import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

import { startOf } from './vodStart.ts';

test('V118-76 a restart goes on where the video was, not at the time it was opened at', () => {
  assert.equal(startOf({ id: '1', at: 600, time: 754.2 }, '1', 600), 754.2);
  // Also behind that time, and for a video opened without one.
  assert.equal(startOf({ id: '1', at: 600, time: 31 }, '1', 600), 31);
  assert.equal(startOf({ id: '1', at: 0, time: 31 }, '1', 0), 31);
});

test('V118-76 a first start, another video or another time asked for: that one', () => {
  assert.equal(startOf(null, '1', 600), 600);
  assert.equal(startOf({ id: '2', at: 600, time: 754 }, '1', 600), 600);
  assert.equal(startOf({ id: '1', at: 600, time: 754 }, '1', 90), 90);
  // Nothing asked for: null, the saved spot decides.
  assert.equal(startOf(null, '1', 0), null);
});

test('V118-76 the VOD player starts through it', () => {
  const src = readFileSync(new URL('./VodPlayer.svelte', import.meta.url), 'utf8');
  assert.match(src, /const \[v, vod, from0, who\] = \[video, id, at, account\];/);
  assert.match(src, /startOf\(seen, vod, from0\)/);
  assert.match(src, /seen = \{ id, at, time \}/);
});
