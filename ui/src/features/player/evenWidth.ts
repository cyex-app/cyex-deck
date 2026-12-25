// V118-71 Linux: H.264 whose width isn't a whole number of 16 px blocks (Twitch's 160p is 284 wide,
// its 480p 852) says in its header (SPS) how much of the last block to cut off. GStreamer's decoder
// before 1.28 takes the cut and the uncut width for a change of size and sets up new picture buffers
// for every frame; when its two threads do that at once it aborts, and the page with it. So the page
// takes the cut out before it appends: 288 and 864 wide, the same picture with a few px of padding on
// the right (`shownWidth` says the true width). The bytes keep their length, so nothing else moves.

import { keyTimes } from './keyTimes.ts';

/** Reads and copies bits, most significant first. */
class Bits {
  at = 0;
  private readonly d: Uint8Array;

  constructor(d: Uint8Array) {
    this.d = d;
  }

  bit(): number {
    const i = this.at >> 3;
    if (i >= this.d.length) throw new RangeError('sps');
    return (this.d[i] >> (7 - (this.at++ & 7))) & 1;
  }
  skip(n: number): void {
    this.at += n;
    if (this.at > this.d.length * 8) throw new RangeError('sps');
  }
  bits(n: number): number {
    let v = 0;
    for (let i = 0; i < n; i++) v = v * 2 + this.bit();
    return v;
  }

  ue(): number {
    let zeros = 0;
    while (!this.bit()) if (++zeros > 31) throw new RangeError('sps');
    return 2 ** zeros - 1 + this.bits(zeros);
  }
}

/** Profiles whose SPS names its colour format and scaling lists. */
const HIGH = new Set([100, 110, 122, 244, 44, 83, 86, 118, 128, 138, 139, 134, 135]);

/** Writes bits into as many bytes as there were. */
class Writer {
  private at = 0;
  private readonly out: Uint8Array;

  constructor(bytes: number) {
    this.out = new Uint8Array(bytes);
  }

  put(v: number, bits: number): void {
    for (let i = bits - 1; i >= 0; i--, this.at++) if (Math.floor(v / 2 ** i) % 2) this.out[this.at >> 3] |= 128 >> (this.at & 7);
  }

  copy(d: Uint8Array, from: number, to: number): void {
    for (let i = from; i < to; i++) this.put((d[i >> 3] >> (7 - (i & 7))) & 1, 1);
  }

  /** Without the zeros at the end. */
  trimmed(): Uint8Array {
    let end = this.out.length;
    while (end && !this.out[end - 1]) end--;
    return this.out.subarray(0, end);
  }
}

/** What the clock's numbers are multiplied by, the first that fits: 1 changes nothing. */
const CLOCKS = [1, 0x01010101, 0x00808081, 0x00404041, 0x00202021, 0x00101011, 0x00080809, 0x00010101, 0x00000101, 3];

/** The clock in the VUI (`at`: its first bit), with `b` right behind the cuts; null without one. */
function timing(b: Bits): { at: number; tick: number; scale: number } | null {
  if (!b.bit()) return null;
  if (b.bit() && b.bits(8) === 255) b.skip(32);
  if (b.bit()) b.skip(1);
  if (b.bit()) {
    b.skip(4);
    if (b.bit()) b.skip(24);
  }
  if (b.bit()) {
    b.ue();
    b.ue();
  }
  if (!b.bit()) return null;
  const at = b.at;
  return { at, tick: b.bits(32), scale: b.bits(32) };
}

function skipScaling(b: Bits, size: number): void {
  let last = 8;
  let next = 8;
  for (let i = 0; i < size; i++) {
    if (next) {
      const v = b.ue();
      next = (last + (v & 1 ? (v + 1) / 2 : -v / 2) + 256) % 256;
    }
    last = next || last;
  }
}

/** Without the emulation prevention bytes (the 03 in 00 00 03). */
function unescaped(d: Uint8Array): Uint8Array {
  const out: number[] = [];
  let zeros = 0;
  for (const v of d) {
    if (zeros >= 2 && v === 3) {
      zeros = 0;
      continue;
    }
    zeros = v ? 0 : zeros + 1;
    out.push(v);
  }
  return Uint8Array.from(out);
}

function escaped(d: Uint8Array): number[] {
  const out: number[] = [];
  let zeros = 0;
  for (const v of d) {
    if (zeros >= 2 && v <= 3) {
      out.push(3);
      zeros = 0;
    }
    zeros = v ? 0 : zeros + 1;
    out.push(v);
  }
  return out;
}

export interface Uncut {
  /** The SPS without the cut left and right, as long as the old one. */
  sps: Uint8Array;
  /** What it said before and says now. */
  width: number;
  coded: number;
}

/** `sps` (a whole NAL unit) without its cut left and right; null when it has none or isn't understood. */
export function uncut(sps: Uint8Array): Uncut | null {
  if ((sps[0] & 0x1f) !== 7) return null;
  try {
    const raw = unescaped(sps);
    const b = new Bits(raw);
    const profile = raw[1];
    b.skip(32);
    b.ue();
    let chroma = 1;
    if (HIGH.has(profile)) {
      chroma = b.ue();
      if (chroma > 3) return null;
      if (chroma === 3) b.skip(1);
      b.ue();
      b.ue();
      b.skip(1);
      if (b.bit()) for (let i = 0; i < (chroma === 3 ? 12 : 8); i++) if (b.bit()) skipScaling(b, i < 6 ? 16 : 64);
    }
    b.ue();
    const order = b.ue();
    if (order === 0) b.ue();
    else if (order === 1) {
      b.skip(1);
      b.ue();
      b.ue();
      const n = b.ue();
      if (n > 255) return null;
      for (let i = 0; i < n; i++) b.ue();
    }
    b.ue();
    b.skip(1);
    const coded = (b.ue() + 1) * 16;
    b.ue();
    if (!b.bit()) b.skip(1);
    b.skip(1);
    if (!b.bit()) return null;
    const from = b.at;
    const left = b.ue();
    const right = b.ue();
    const to = b.at;
    const width = coded - (left + right) * (chroma === 1 || chroma === 2 ? 2 : 1);
    if (width === coded || width <= 0) return null;
    b.ue();
    b.ue();
    const time = timing(b);
    // Both cuts become 0 (one bit each); the rest moves up, zeros fill the end. Moved, it may need
    // more escape bytes than there is room for: almost always the clock's two numbers with their
    // long runs of 0 (1 and 60). The same clock in bigger numbers has none.
    for (const by of time ? CLOCKS : [1]) {
      if (time && time.scale * by >= 2 ** 31) continue;
      const w = new Writer(raw.length);
      w.copy(raw, 0, from);
      w.put(3, 2);
      if (time) {
        w.copy(raw, to, time.at);
        w.put(time.tick * by, 32);
        w.put(time.scale * by, 32);
        w.copy(raw, time.at + 64, raw.length * 8);
      } else w.copy(raw, to, raw.length * 8);
      const bytes = escaped(w.trimmed());
      if (bytes.length > sps.length) continue;
      const same = new Uint8Array(sps.length);
      same.set(bytes);
      return { sps: same, width, coded };
    }
    return null;
  } catch {
    return null;
  }
}

/** Where `what` starts in `d` from `at` on, or -1. */
function find(d: Uint8Array, what: Uint8Array, at = 0): number {
  for (let i = d.indexOf(what[0], at); i >= 0 && i + what.length <= d.length; i = d.indexOf(what[0], i + 1)) {
    let k = 1;
    while (k < what.length && d[i + k] === what[k]) k++;
    if (k === what.length) return i;
  }
  return -1;
}

const name = (s: string): Uint8Array => Uint8Array.from(s, (c) => c.charCodeAt(0));
const AVCC = name('avcC');
const AVC1 = name('avc1');
const TKHD = name('tkhd');

/** The width the init segment itself gives, in the picture's entry (`avc1`) and its track (`tkhd`):
 *  GStreamer cuts the picture to it whatever the header says. */
function widen(d: Uint8Array, from: number, to: number): void {
  const v = new DataView(d.buffer, d.byteOffset, d.length);
  // `ftyp` names avc1 as well, so the first one isn't always the picture's.
  for (let i = find(d, AVC1); i >= 0; i = find(d, AVC1, i + 4)) {
    if (i + 30 <= d.length && v.getUint16(i + 28) === from) v.setUint16(i + 28, to);
  }
  for (let i = find(d, TKHD); i >= 0; i = find(d, TKHD, i + 4)) {
    // Its last two numbers: width and height, 16.16.
    const end = i < 4 ? 0 : i - 4 + v.getUint32(i - 4);
    if (end > i + 12 && end <= d.length && v.getUint32(end - 8) === from * 65536) v.setUint32(end - 8, to * 65536);
  }
}
const isInit = (d: Uint8Array): boolean => d.length > 8 && d[4] === 0x66 && d[5] === 0x74 && d[6] === 0x79 && d[7] === 0x70;

/** The SPS units in an init segment's `avcC` box. */
function spsIn(d: Uint8Array): Uint8Array[] {
  const box = find(d, AVCC);
  if (box < 0 || box + 10 > d.length) return [];
  const out: Uint8Array[] = [];
  let at = box + 10;
  for (let n = d[box + 9] & 0x1f; n > 0 && at + 2 <= d.length; n--) {
    const len = (d[at] << 8) | d[at + 1];
    if (!len || at + 2 + len > d.length) break;
    out.push(d.subarray(at + 2, at + 2 + len));
    at += 2 + len;
  }
  return out;
}

/** Takes the cut out of one stream's segments as they go in. */
export class EvenWidth {
  private was: { from: Uint8Array; to: Uint8Array; width: number; coded: number } | null = null;

  /** Changes `d` (an fMP4 init or media segment) in place. */
  pass(d: Uint8Array): void {
    if (isInit(d)) {
      const all = spsIn(d);
      // hls.js appends the same init again: it has been here already.
      if (this.was && all.some((s) => find(s, this.was!.to) === 0)) return;
      this.was = null;
      for (const s of all) {
        const u = uncut(s);
        if (!u) continue;
        this.was = { from: s.slice(), to: u.sps, width: u.width, coded: u.coded };
        s.set(u.sps);
        widen(d, u.width, u.coded);
      }
      return;
    }
    if (!this.was) return;
    // hls.js leaves the header in the pictures too: once per key frame.
    for (let i = find(d, this.was.from); i >= 0; i = find(d, this.was.from, i + this.was.to.length)) d.set(this.was.to, i);
  }

  /** The true width of a picture `shown` px wide. */
  width(shown: number): number {
    return this.was && shown === this.was.coded ? this.was.width : shown;
  }
}

interface Triggers {
  trigger: (event: never, data: never) => boolean;
}

const streams = new WeakMap<object, EvenWidth>();

/** The true width of `video`'s picture (0 without one): `videoWidth` less the padding. */
export function pictureWidth(video: HTMLVideoElement): number {
  return streams.get(video)?.width(video.videoWidth) ?? video.videoWidth;
}

/** Every video segment `hls` loads for `video` goes through `even` and `keyTimes` before it is appended. */
export function evenVideo(video: object, hls: object, appending: string, even = new EvenWidth()): void {
  streams.set(video, even);
  const h = hls as Triggers;
  const trigger = h.trigger.bind(hls);
  h.trigger = (event, data) => {
    if ((event as string) === appending) {
      const d = data as { type: string; data: Uint8Array };
      if (d.type === 'video' || d.type === 'audiovideo') {
        even.pass(d.data);
        keyTimes(d.data);
      }
    }
    return trigger(event, data);
  };
}
