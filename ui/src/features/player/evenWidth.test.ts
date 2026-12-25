import assert from 'node:assert/strict';
import { test } from 'node:test';
import { EvenWidth, evenVideo, pictureWidth, uncut } from './evenWidth.ts';

const hex = (s: string): Uint8Array => Uint8Array.from(s.match(/../g)!.map((x) => parseInt(x, 16)));
const str = (d: Uint8Array): string => [...d].map((v) => v.toString(16).padStart(2, '0')).join('');

// Real SPS units (x264, and a Twitch-like 160p), each with its colour and timing part (VUI).
const SPS = {
  p160main: '6764000cacd941215efc0440000003004000000f03c50a6580', // 284x160 High
  p480high: '6764001facd940d83de7f016a0202028000003000800000301e078c18cb0', // 852x480
  p480main: '674d401feca06c1ef3f80880000003008000001e078c18cb',
  p160base: '6742c00cd901215efc0440000003004000000f03c50a92', // 284x160 Baseline
  p474: '6764001facd940d83de793016a02040480000003008000001e078c18cb', // cut right and bottom
  four: '6764001facd940d83dd9513016a0204048000003000800000301e078c18cb0', // cut on all four sides
  p1080: '67640028acd940780227e5c044000003000400000300f03c60c658', // cut at the bottom only
  p360: '6764001eacd940a02ff970110000030001000003003c0f162d96', // 640x360: bottom only
  p720: '67640020acd9405005bb016a04040280000003008000003c078c18cb', // no cut
};

const CUT = [
  ['p160main', 284, 288],
  ['p160base', 284, 288],
  ['p480high', 852, 864],
  ['p480main', 852, 864],
  ['p474', 852, 864],
  ['four', 852, 864],
] as const;

for (const [name, width, coded] of CUT) {
  test(`V118-71 the cut left and right goes from an H.264 header: ${name}`, () => {
    const before = hex(SPS[name]);
    const u = uncut(before)!;
    assert.deepEqual([u.width, u.coded], [width, coded]);
    assert.equal(u.sps.length, before.length);
    assert.equal(str(before), SPS[name]);
    // Nothing is left to cut, and it is still read to the end.
    assert.equal(uncut(u.sps), null);
    // Nothing in it looks like the start of the next unit (the zeros that fill the end aside).
    const pairs = str(u.sps).replace(/(00)+$/, '').match(/../g)!;
    for (let i = 2; i < pairs.length; i++) assert.ok(!(pairs[i - 2] === '00' && pairs[i - 1] === '00' && Number(`0x${pairs[i]}`) < 3), `${i}`);
  });
}

test('V118-71 a header without that cut, or one that can’t be read, stays as it is', () => {
  for (const s of [SPS.p1080, SPS.p360, SPS.p720]) assert.equal(uncut(hex(s)), null);
  for (let n = 0; n < 12; n++) assert.equal(uncut(hex(SPS.p480high).subarray(0, n)), null, `${n} bytes`);
  assert.equal(uncut(new Uint8Array(40)), null);
  assert.equal(uncut(new Uint8Array(40).fill(255)), null);
  // A picture header (PPS) isn't one.
  assert.equal(uncut(hex('68ebe3cb22c0')), null);
  uncut(Uint8Array.from({ length: 60 }, (_, i) => (i ? (i * 73) % 251 : 0x67)));
});

const box = (type: string, body: Uint8Array): Uint8Array => {
  const d = new Uint8Array(8 + body.length);
  new DataView(d.buffer).setUint32(0, d.length);
  for (let i = 0; i < 4; i++) d[4 + i] = type.charCodeAt(i);
  d.set(body, 8);
  return d;
};
const join = (...p: Uint8Array[]): Uint8Array => Uint8Array.from(p.flatMap((x) => [...x]));
const pps = hex('68ebe3cb22c0');
const init = (sps: string, width = 0): Uint8Array => {
  const s = hex(sps);
  const avcc = join(hex('01'), s.subarray(1, 4), hex('ffe1'), hex(s.length.toString(16).padStart(4, '0')), s, hex('01'), hex('0006'), pps);
  const entry = new Uint8Array(78);
  new DataView(entry.buffer).setUint16(24, width);
  const track = new Uint8Array(84);
  new DataView(track.buffer).setUint32(76, width * 65536);
  return join(box('ftyp', hex('69736f6d0000000161766331')), box('moov', join(box('tkhd', track), box('avc1', join(entry, box('avcC', avcc))))));
};
const media = (sps: string): Uint8Array => join(box('moof', new Uint8Array(20)), box('mdat', join(hex('0000000209f0'), hex('00'), hex(sps), new Uint8Array(50).fill(0x67), hex(sps), hex('aa'))));

test('V118-71 changes the header in the init and in the pictures, and no other byte', () => {
  const e = new EvenWidth();
  const to = str(uncut(hex(SPS.p160main))!.sps);
  for (const make of [init, media]) {
    const d = make(SPS.p160main);
    const was = str(d);
    e.pass(d);
    assert.equal(str(d), was.replaceAll(SPS.p160main, to));
    assert.ok(str(d).includes(to));
  }
  assert.deepEqual([e.width(288), e.width(1280)], [284, 1280]);
});

test('V118-71 the init’s own width follows, and only when it is the cut one', () => {
  for (const [sps, width, now] of [[SPS.p160main, 284, 288], [SPS.p160main, 1280, 1280], [SPS.p720, 1280, 1280], [SPS.p480high, 852, 864]] as const) {
    const d = init(sps, width);
    new EvenWidth().pass(d);
    const v = new DataView(d.buffer);
    const text = String.fromCharCode(...d);
    assert.equal(v.getUint16(text.lastIndexOf('avc1') + 28), now);
    assert.equal(v.getUint32(text.indexOf('tkhd') + 80) / 65536, now);
  }
});

test('V118-71 goes on after hls.js appends the same init again, and stops at another quality', () => {
  const e = new EvenWidth();
  const i = init(SPS.p480high);
  e.pass(i);
  e.pass(i);
  const m = media(SPS.p480high);
  e.pass(m);
  assert.ok(!str(m).includes(SPS.p480high));
  e.pass(init(SPS.p720));
  const other = media(SPS.p480high);
  const was = str(other);
  e.pass(other);
  assert.equal(str(other), was);
  assert.equal(e.width(864), 864);
});

test('V118-71 touches video only, before it is appended', () => {
  const seen: string[] = [];
  const hls = { trigger: (_: string, d: { data: Uint8Array }) => (seen.push(str(d.data)), true) };
  const video = { videoWidth: 288 } as HTMLVideoElement;
  assert.equal(pictureWidth(video), 288);
  evenVideo(video, hls, 'a');
  hls.trigger('a', { type: 'audio', data: init(SPS.p160main) } as never);
  hls.trigger('b', { type: 'video', data: init(SPS.p160main) } as never);
  hls.trigger('a', { type: 'video', data: init(SPS.p160main) } as never);
  assert.deepEqual(seen.map((s) => s.includes(SPS.p160main)), [true, true, false]);
  assert.equal(pictureWidth(video), 284);
});

test('V118-104 the player’s video goes through the key frame correction, its sound doesn’t', () => {
  // moof > traf > trun with one key frame: 1440 ticks long, shown 2970 after decoding, so past the end.
  const piece = () => hex('000000346d6f6f660000002c74726166000000247472756e01000f01000000010000003c000005a00000001e0200000000000b9a');
  const lasts: number[] = [];
  const hls = { trigger: (_: string, d: { data: Uint8Array }) => (lasts.push(new DataView(d.data.buffer).getUint32(36)), true) };
  evenVideo({}, hls, 'a');
  hls.trigger('a', { type: 'audio', data: piece() } as never);
  hls.trigger('a', { type: 'video', data: piece() } as never);
  assert.deepEqual(lasts, [1440, 3060]);
});
