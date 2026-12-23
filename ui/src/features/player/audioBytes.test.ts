import assert from 'node:assert/strict';
import { test } from 'node:test';

import { aacFrames, aacTrack } from './aacFrames.ts';
import { AudioBytes } from './audioBytes.ts';

const u32 = (n: number) => [(n >>> 24) & 255, (n >>> 16) & 255, (n >>> 8) & 255, n & 255];
const str = (s: string) => [...s].map((c) => c.charCodeAt(0));
const box = (type: string, ...parts: number[][]) => {
  const body = parts.flat();
  return [...u32(body.length + 8), ...str(type), ...body];
};
const zeros = (n: number) => new Array<number>(n).fill(0);

/** Video track 1 and AAC-LC track 2, 48 kHz stereo. */
const init = (asc = [0x11, 0x90]) => {
  const esds = box('esds', u32(0), [3, 0x80, 0x80, 0x80, 22 + asc.length], [0, 1, 0], [4, 15 + asc.length, 0x40, 0x15], zeros(11), [5, asc.length, ...asc]);
  const trak = (id: number, entry: number[]) =>
    box('trak', box('tkhd', u32(0), zeros(8), u32(id), zeros(8)), box('mdia', box('mdhd', u32(0), zeros(8), u32(48_000), u32(0)), box('minf', box('stbl', box('stsd', u32(0), u32(1), entry)))));
  return Uint8Array.from([...box('ftyp', str('isom')), ...box('moov', trak(1, box('avc1', zeros(78))), trak(2, box('mp4a', zeros(28), esds)), box('mvex', box('trex', u32(0), u32(2), u32(1), u32(1024), u32(0), u32(0))))]);
};
/** A segment with video (3 bytes) and sound frames of `sizes` from `time` on. */
const segment = (time: number, sizes: number[], fill = 9) => {
  const moof = (offset: number) =>
    box('moof', box('mfhd', u32(0), u32(1)),
      box('traf', box('tfhd', u32(0x020000), u32(1)), box('tfdt', u32(0), u32(time)), box('trun', u32(0x201), u32(1), u32(offset), u32(3))),
      box('traf', box('tfhd', u32(0x020000), u32(2)), box('tfdt', u32(0x01000000), u32(0), u32(time)), box('trun', u32(0x201), u32(sizes.length), u32(offset + 3), sizes.flatMap(u32))));
  const n = moof(0).length + 8;
  return Uint8Array.from([...moof(n), ...box('mdat', [1, 1, 1], sizes.flatMap((s) => new Array<number>(s).fill(fill)))]);
};

test('the sound track of a muxed init segment', () => {
  assert.deepEqual(aacTrack(init()), { id: 2, timescale: 48_000, profile: 1, rate: 3, channels: 2, duration: 1024, size: 0 });
  // HE-AAC: its core is LC at the first rate.
  assert.equal(aacTrack(init([0x2b, 0x11, 0x88]))?.profile, 1);
  assert.equal(aacTrack(segment(0, [4])), null);
  for (let n = 0; n < init().length; n += 3) assert.doesNotThrow(() => aacTrack(init().subarray(0, n)));
});

test('frames come out as ADTS with their media times', () => {
  const t = aacTrack(init())!;
  const f = aacFrames(t, segment(96_000, [4, 600]), -1);
  assert.deepEqual(f.map((x) => +x.start.toFixed(4)), [1, 1.0213]);
  assert.deepEqual([...f[0].adts], [0xff, 0xf1, 0x4c, 0x80, 1, 0x7f, 0xfc, 9, 9, 9, 9]);
  const b = f[1].adts;
  assert.equal(((b[3] & 3) << 11) | (b[4] << 3) | (b[5] >> 5), 607);
  assert.ok(b.subarray(7).every((x) => x === 9), 'none of the video');
  // Two pieces in one append; a cut one gives what is whole.
  const two = Uint8Array.from([...segment(0, [4]), ...segment(1024, [5])]);
  assert.equal(aacFrames(t, two, 0).length, 2);
  for (let n = 0; n < two.length; n++) assert.ok(aacFrames(t, two.subarray(0, n), 0).length <= 2);
});

test('what is appended again takes the old place, and old sound goes', () => {
  let now = 0;
  const a = new AudioBytes(() => now);
  const put = (time: number, n: number, fill = 9) => a.append({ type: 'audiovideo', data: segment(time, new Array(n).fill(4), fill), offset: 0 });
  put(0, 3);
  assert.equal(a.between(0, 99).length, 0, 'no init yet');
  a.append({ type: 'audiovideo', data: init() });
  put(0, 4);
  put(4096, 4);
  put(2048, 4, 7);
  assert.deepEqual(a.between(0, 99).map((x) => x.adts[7]), [9, 9, 7, 7, 7, 7, 9, 9]);
  a.append({ type: 'video', data: segment(0, [4], 1) });
  assert.equal(a.between(0, 99).length, 8);
  now = 30;
  put(48_000 * 30, 2);
  assert.equal(a.between(0, 99).length, 2);
  // Captions running: 20 s stay for a seek back.
  let calls = 0;
  const off = a.listen(() => calls++);
  now = 45;
  put(48_000 * 45, 2);
  assert.deepEqual([a.between(0, 99).length, calls], [4, 1]);
  off();
  a.clear();
  put(0, 4);
  assert.equal(a.between(0, 99).length, 0, 'a new source needs its own init');
});
