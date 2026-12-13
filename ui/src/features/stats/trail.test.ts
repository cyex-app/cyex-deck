import assert from 'node:assert/strict';
import { test } from 'node:test';

import { Trail, TRAIL_MAX } from './trail.ts';

type Sub = string;

test('back goes off the channel page to the list it came from, then to the page before', () => {
  let t = new Trail<string, Sub>('overview');
  assert.equal(t.canBack, false);
  t = t.push('channel:xqc');
  t = t.push('category:jc');
  assert.deepEqual(t.here, { page: 'overview', stack: ['channel:xqc', 'category:jc'] });
  t = t.back() as Trail<string, Sub>;
  assert.deepEqual(t.here.stack, ['channel:xqc']);
  t = t.back() as Trail<string, Sub>;
  assert.deepEqual(t.here, { page: 'overview', stack: [] });
  assert.equal(t.back(), null);
});

test('page switches are kept, with what was open on them', () => {
  let t = new Trail<string, Sub>('overview').push('day:1');
  t = t.go('channels').push('channel:a');
  assert.equal(t.go('channels').here.stack.length, 0);
  assert.equal(new Trail<string, Sub>('x').go('x').canBack, false);
  t = t.back() as Trail<string, Sub>;
  assert.deepEqual(t.here, { page: 'channels', stack: [] });
  t = t.back() as Trail<string, Sub>;
  assert.deepEqual(t.here, { page: 'overview', stack: ['day:1'] });
  t = t.back() as Trail<string, Sub>;
  assert.deepEqual(t.here, { page: 'overview', stack: [] });
  assert.equal(t.canBack, false);
});

test('escape only leaves sub pages', () => {
  const t = new Trail<string, Sub>('overview').go('chat');
  assert.equal(t.up(), null);
  assert.ok(t.canBack);
  assert.deepEqual(t.push('c').up()?.here, { page: 'chat', stack: [] });
});

test('a place from outside starts a fresh trail; the trail is capped', () => {
  const t = Trail.at<string, Sub>({ page: 'channels', stack: ['channel:a'] });
  assert.deepEqual(t.back()?.here, { page: 'channels', stack: [] });
  assert.equal(t.back()?.back(), null);
  let long = new Trail<string, Sub>('p0');
  for (let i = 1; i <= TRAIL_MAX + 10; i++) long = long.go(`p${i}`);
  assert.equal(long.before.length, TRAIL_MAX);
});
