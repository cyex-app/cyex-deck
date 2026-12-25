import assert from 'node:assert/strict';
import { test } from 'node:test';
import { keyTimes } from './keyTimes.ts';

const KEY = 0x2000000;
const P = 0x1010000;
type Sample = [lasts: number, size: number, flags: number, after: number];

const box = (type: string, ...parts: Uint8Array[]): Uint8Array => {
  const n = parts.reduce((s, p) => s + p.length, 8);
  const d = new Uint8Array(n);
  new DataView(d.buffer).setUint32(0, n);
  d.set([...type].map((c) => c.charCodeAt(0)), 4);
  let at = 8;
  for (const p of parts) d.set(p, at), (at += p.length);
  return d;
};
const words = (...n: number[]): Uint8Array => {
  const d = new Uint8Array(n.length * 4);
  n.forEach((x, i) => new DataView(d.buffer).setUint32(i * 4, x));
  return d;
};
/** As hls.js writes them. */
const piece = (samples: Sample[], flags = 0xf01): Uint8Array => {
  const trun = box('trun', words(0x01000000 + flags, samples.length, 142, ...samples.flat()));
  const moof = box('moof', box('mfhd', words(0, 1)), box('traf', box('tfhd', words(0, 1)), box('tfdt', words(0x01000000, 0, 282617910)), trun));
  return new Uint8Array([...moof, ...box('mdat', new Uint8Array(40).fill(7))]);
};
const lasts = (d: Uint8Array, n: number): number[] => {
  const at = d.findIndex((_, i) => d[i] === 0x74 && d[i + 1] === 0x72 && d[i + 2] === 0x75 && d[i + 3] === 0x6e) + 16;
  return Array.from({ length: n }, (_, i) => new DataView(d.buffer).getUint32(at + i * 16));
};

test('V118-104 the pieces that hung the tester’s player last a little past their key frame', () => {
  // Real ones, 2026/12/25: two pictures at 60 fps, the key frame shown 33 or 34 ms after decoding.
  for (const [key, next, after, now] of [[1440, 1440, 2970, 1620], [1530, 1530, 3060, 1620]] as const) {
    const d = piece([[key, 30, KEY, after], [next, 10, P, 6030]]);
    const size = d.length;
    assert.equal(keyTimes(d), 1);
    assert.deepEqual(lasts(d, 2), [key, now]);
    assert.equal(d.length, size);
    assert.equal(keyTimes(d), 0, 'once');
  }
});

test('V118-104 nothing else changes', () => {
  for (const samples of [
    [[1530, 30, KEY, 2970], [1530, 10, P, 6030]], // ends 1 ms after it
    [[1440, 30, KEY, 2970], [1530, 10, P, 6030], [1530, 10, P, 1530]], // three pictures
    [[1530, 30, KEY, 0]], // no B-frames
    [[1530, 30, P, 1530], [1530, 10, P, 5940]], // no key frame: these always went through
  ] as Sample[][]) {
    const d = piece(samples);
    const was = d.slice();
    assert.equal(keyTimes(d), 0);
    assert.deepEqual(d, was);
  }
});

test('V118-104 a key frame alone, or behind other pictures', () => {
  const one = piece([[1530, 30, KEY, 3060]]);
  assert.equal(keyTimes(one), 1);
  assert.deepEqual(lasts(one, 1), [3150]);
  const later = piece([[1500, 30, P, 0], [1500, 30, KEY, 3000]]);
  assert.equal(keyTimes(later), 1);
  assert.deepEqual(lasts(later, 2), [1500, 3090]);
});

test('V118-104 a piece of a view, other boxes and broken ones are safe', () => {
  const d = piece([[1440, 30, KEY, 2970], [1530, 10, P, 4500]]);
  const inside = new Uint8Array(d.length + 9);
  inside.set(d, 5);
  assert.equal(keyTimes(inside.subarray(5, 5 + d.length)), 1);
  assert.equal(keyTimes(piece([[1440, 30, KEY, 2970]], 0x701)), 0);
  for (let n = 0; n < d.length; n += 3) keyTimes(piece([[1440, 30, KEY, 2970]]).subarray(0, n));
  const huge = piece([[1440, 30, KEY, 2970]]);
  new DataView(huge.buffer).setUint32(4 + huge.findIndex((_, i) => huge[i] === 0x74 && huge[i + 1] === 0x72 && huge[i + 2] === 0x75) + 4, 0xffffffff);
  assert.equal(keyTimes(huge), 0);
  assert.equal(keyTimes(new Uint8Array(0)), 0);
});
