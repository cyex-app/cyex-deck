import assert from 'node:assert/strict';
import { test } from 'node:test';

import { hostKind } from '../features/player/hostKind.ts';
import { StutterWindow } from './stutter.ts';

test('V116-42 a quiet window sends nothing, a stutter one line with counts and the worst', () => {
  const w = new StutterWindow();
  w.task(50);
  w.gap(100);
  assert.equal(w.take(), null);
  w.task(180.4);
  w.task(120);
  w.gap(250);
  assert.deepEqual(w.take(), { longTasks: 2, longestMs: 180, frameGaps: 1, worstGapMs: 250 });
  assert.equal(w.take(), null, 'counts start over');
});

test('V116-42 player requests keep only the kind of host', () => {
  assert.equal(hostKind('http://cyexhls.localhost/live/abc.m3u8?token=x'), 'hls');
  assert.equal(hostKind('https://video-weaver.fra05.hls.ttvnw.net/v1/segment/x.ts?sig=y'), 'hls');
  assert.equal(hostKind('https://usher.ttvnw.net/api/channel/hls/name.m3u8'), 'hls');
  assert.equal(hostKind('http://127.0.0.1:9300/x'), 'local');
  assert.equal(hostKind('https://example.com/x'), 'other');
  assert.equal(hostKind(''), '');
});
