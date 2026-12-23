// Captions on Linux: the AAC frames in what hls.js appends (fMP4, its own from TS or the
// stream's), as ADTS, with their media times. Pure.

export interface AacFrame {
  /** Media time of the first sample, s. */
  start: number;
  duration: number;
  /** One ADTS frame. */
  adts: Uint8Array;
}

/** The sound track of an init segment. */
export interface AacTrack {
  id: number;
  timescale: number;
  /** ADTS profile (object type - 1), rate index and channel setting. */
  profile: number;
  rate: number;
  channels: number;
  /** `trex` defaults. */
  duration: number;
  size: number;
}

interface Box {
  type: string;
  /** Payload. */
  from: number;
  to: number;
  /** Where the box itself starts. */
  at: number;
}

const view = (b: Uint8Array) => new DataView(b.buffer, b.byteOffset, b.byteLength);

function* boxes(b: Uint8Array, from = 0, to = b.length): Generator<Box> {
  const v = view(b);
  let at = from;
  while (at + 8 <= to) {
    let size = v.getUint32(at), head = 8;
    if (size === 1 && at + 16 <= to) {
      size = v.getUint32(at + 8) * 2 ** 32 + v.getUint32(at + 12);
      head = 16;
    } else if (size === 0) size = to - at;
    if (size < head || at + size > to) return;
    yield { type: String.fromCharCode(b[at + 4], b[at + 5], b[at + 6], b[at + 7]), from: at + head, to: at + size, at };
    at += size;
  }
}

function find(b: Uint8Array, path: string[], from = 0, to = b.length): Box | null {
  let r: Box | null = null;
  for (const type of path) {
    r = null;
    for (const x of boxes(b, from, to)) {
      if (x.type !== type) continue;
      r = x;
      break;
    }
    if (!r) return null;
    ({ from, to } = r);
  }
  return r;
}

/** AudioSpecificConfig in an `esds` payload: descriptors 3, 4, 5. */
function specific(b: Uint8Array, from: number, to: number): { type: number; rate: number; channels: number } | null {
  let at = from + 4;
  while (at < to) {
    const tag = b[at++];
    let size = 0;
    for (let i = 0; i < 4 && at < to; i++) {
      const c = b[at++];
      size = (size << 7) | (c & 0x7f);
      if (!(c & 0x80)) break;
    }
    if (tag === 3) at += 3;
    else if (tag === 4) at += 13;
    else if (tag === 5) {
      if (size < 2 || at + 2 > to) return null;
      return { type: b[at] >> 3, rate: ((b[at] & 7) << 1) | (b[at + 1] >> 7), channels: (b[at + 1] >> 3) & 15 };
    } else at += size;
  }
  return null;
}

/** The AAC track of an init segment (`moov`), null without one. */
export function aacTrack(init: Uint8Array): AacTrack | null {
  const moov = find(init, ['moov']);
  if (!moov) return null;
  const v = view(init);
  for (const trak of boxes(init, moov.from, moov.to)) {
    if (trak.type !== 'trak') continue;
    const tkhd = find(init, ['tkhd'], trak.from, trak.to);
    const mdhd = find(init, ['mdia', 'mdhd'], trak.from, trak.to);
    const stsd = find(init, ['mdia', 'minf', 'stbl', 'stsd'], trak.from, trak.to);
    const mp4a = stsd && find(init, ['mp4a'], stsd.from + 8, stsd.to);
    const esds = mp4a && find(init, ['esds'], mp4a.from + 28, mp4a.to);
    const c = esds && specific(init, esds.from, esds.to);
    if (!tkhd || !mdhd || !c || c.type < 1 || c.rate > 12 || c.channels < 1 || c.channels > 7) continue;
    const id = v.getUint32(tkhd.from + (init[tkhd.from] ? 20 : 12));
    const track: AacTrack = {
      id,
      timescale: v.getUint32(mdhd.from + (init[mdhd.from] ? 20 : 12)),
      // HE-AAC (5, 29) names its core's rate first; the core is LC.
      profile: c.type > 4 ? 1 : c.type - 1,
      rate: c.rate,
      channels: c.channels,
      duration: 1024,
      size: 0,
    };
    const mvex = find(init, ['mvex'], moov.from, moov.to);
    if (mvex) {
      for (const x of boxes(init, mvex.from, mvex.to)) {
        if (x.type !== 'trex' || v.getUint32(x.from + 4) !== id) continue;
        track.duration = v.getUint32(x.from + 12) || track.duration;
        track.size = v.getUint32(x.from + 16);
      }
    }
    return track.timescale ? track : null;
  }
  return null;
}

function adts(t: AacTrack, body: Uint8Array): Uint8Array {
  const n = body.length + 7;
  const f = new Uint8Array(n);
  f[0] = 0xff;
  f[1] = 0xf1;
  f[2] = (t.profile << 6) | (t.rate << 2) | (t.channels >> 2);
  f[3] = ((t.channels & 3) << 6) | (n >> 11);
  f[4] = (n >> 3) & 0xff;
  f[5] = ((n & 7) << 5) | 0x1f;
  f[6] = 0xfc;
  f.set(body, 7);
  return f;
}

/** The AAC frames of `data` (`moof`+`mdat` pairs), `offset` s later than the segment says. */
export function aacFrames(t: AacTrack, data: Uint8Array, offset: number): AacFrame[] {
  const out: AacFrame[] = [];
  const v = view(data);
  for (const moof of boxes(data)) {
    if (moof.type !== 'moof') continue;
    for (const traf of boxes(data, moof.from, moof.to)) {
      if (traf.type !== 'traf') continue;
      const tfhd = find(data, ['tfhd'], traf.from, traf.to);
      const tfdt = find(data, ['tfdt'], traf.from, traf.to);
      if (!tfhd || !tfdt || v.getUint32(tfhd.from + 4) !== t.id) continue;
      const flags = v.getUint32(tfhd.from) & 0xffffff;
      let p = tfhd.from + 8, { duration, size } = t;
      let at = moof.at;
      if (flags & 1) {
        at = v.getUint32(p) * 2 ** 32 + v.getUint32(p + 4);
        p += 8;
      }
      if (flags & 2) p += 4;
      if (flags & 8) (duration = v.getUint32(p)), (p += 4);
      if (flags & 16) size = v.getUint32(p);
      let time = data[tfdt.from] ? v.getUint32(tfdt.from + 4) * 2 ** 32 + v.getUint32(tfdt.from + 8) : v.getUint32(tfdt.from + 4);
      let next = at;
      for (const trun of boxes(data, traf.from, traf.to)) {
        if (trun.type !== 'trun') continue;
        const f = v.getUint32(trun.from) & 0xffffff;
        const count = v.getUint32(trun.from + 4);
        let q = trun.from + 8;
        if (f & 1) (next = at + v.getInt32(q)), (q += 4);
        if (f & 4) q += 4;
        const step = 4 * (+!!(f & 0x100) + +!!(f & 0x200) + +!!(f & 0x400) + +!!(f & 0x800));
        for (let i = 0; i < count && q + step <= trun.to; i++, q += step) {
          const d = f & 0x100 ? v.getUint32(q) : duration;
          const n = f & 0x200 ? v.getUint32(q + (f & 0x100 ? 4 : 0)) : size;
          if (next < 0 || next + n > data.length) return out;
          // 13 bits hold an ADTS frame's length.
          if (n > 0 && n + 7 < 8192) {
            out.push({ start: time / t.timescale + offset, duration: d / t.timescale, adts: adts(t, data.subarray(next, next + n)) });
          }
          time += d;
          next += n;
        }
      }
    }
  }
  return out;
}
