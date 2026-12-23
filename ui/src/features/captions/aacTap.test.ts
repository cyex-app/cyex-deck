import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { AacFrame } from '../player/aacFrames.ts';
import { audioBytes } from '../player/audioBytes.ts';
import { BATCH, batches, LEAD, tapAac } from './aacTap.ts';
import { frameAac, HEADER } from './wire.ts';

const D = 1024 / 48_000;
const frames = (from: number, n: number): AacFrame[] => Array.from({ length: n }, (_, i) => ({ start: from + i * D, duration: D, adts: Uint8Array.of(i) }));

test('messages are cut at the limit and at holes', () => {
  assert.deepEqual(batches(frames(0, BATCH + 3)).map((b) => b.count), [BATCH, 3]);
  const b = batches([...frames(0, 2), ...frames(1, 2)]);
  assert.deepEqual(b.map((x) => [x.start, x.count, ...x.adts]), [[0, 2, 0, 1], [1, 2, 0, 1]]);
  assert.deepEqual(batches([]), []);
});

test('the AAC body matches app/src/captions/frame.rs', () => {
  const b = frameAac({ session: 3, generation: 2, sequence: 9, start: 12.25 }, Uint8Array.of(7, 8, 9));
  assert.deepEqual([...b.subarray(0, 4)], [...Buffer.from('CCA2')]);
  assert.equal(new DataView(b.buffer).getUint32(24, true), 3);
  assert.deepEqual([...b.subarray(HEADER)], [7, 8, 9]);
});

class Video extends EventTarget {
  currentTime = 0;
  paused = false;
  seeking = false;
  playbackRate = 1;
  to(t: number, event = 'timeupdate') {
    this.currentTime = t;
    this.dispatchEvent(new Event(event));
  }
}

test('sound goes out once, just before it is heard; a seek starts a new generation', () => {
  const v = new Video(), video = v as unknown as HTMLVideoElement;
  const got: { t: number; g: number; n: number }[] = [];
  audioBytes(video).add(frames(0, 470)); // 10 s
  const t = tapAac(video, (adts, start, g) => got.push({ t: start, g, n: adts.length }));
  const upTo = () => got.reduce((n, x) => n + x.n, 0) * D;
  assert.ok(Math.abs(upTo() - LEAD) < 2 * D);
  for (let s = 0.25; s <= 2; s += 0.25) v.to(s);
  assert.ok(Math.abs(upTo() - 2 - LEAD) < 2 * D, `${upTo()}`);
  assert.ok(got.every((x) => x.g === 1));
  v.paused = true;
  const n = got.length;
  v.to(2.1);
  assert.equal(got.length, n, 'nothing while paused');
  v.paused = false;
  // Far ahead: a new generation from there.
  v.to(8, 'seeking');
  v.to(8);
  assert.deepEqual([got[n].g, Math.abs(got[n].t - 8) < 2 * D], [2, true]);
  t.stop();
  const m = got.length;
  v.to(8.5);
  assert.equal(got.length, m, 'stopped');
});
