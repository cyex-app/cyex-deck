// Captions pass 2: the capture side's DSP, shared by the audio worklet (tap.worklet.ts) and
// the unit tests. Nothing here allocates after construction: it runs in the audio callback.

/** The recogniser's rate. */
export const OUT_RATE = 16_000;

/** Phases of the fractional delay table; rows in between are interpolated. */
const PHASES = 256;
/** Stopband attenuation of the anti-alias filter, dB. */
const ATTENUATION = 70;

function bessel0(x: number): number {
  let sum = 1, term = 1;
  for (let k = 1; k < 50; k++) {
    term *= (x / (2 * k)) ** 2;
    sum += term;
    if (term < 1e-12 * sum) break;
  }
  return sum;
}

/** One kernel per rate pair, shared by every tap in the worklet scope (about 100 KB at 48 kHz). */
const kernels = new Map<string, { half: number; table: Float32Array }>();

function kernel(inRate: number, outRate: number): { half: number; table: Float32Array } {
  const key = `${inRate}/${outRate}`;
  const known = kernels.get(key);
  if (known) return known;
  const ratio = Math.max(1, inRate / outRate);
  // Pass up to 7/16 of the output rate (7 kHz), stop from 9/16 (9 kHz): whatever folds back
  // lands above 7 kHz, outside the band speech models use. Cut-off in the middle (8 kHz).
  const cutoff = 0.5 / ratio;
  const transition = 0.125 / ratio;
  const taps = Math.ceil((ATTENUATION - 7.95) / (2.285 * 2 * Math.PI * transition));
  const half = Math.max(2, Math.ceil(taps / 2));
  const beta = 0.1102 * (ATTENUATION - 8.7);
  const width = 2 * half;
  const table = new Float32Array((PHASES + 1) * width);
  const norm = bessel0(beta);
  for (let p = 0; p <= PHASES; p++) {
    const frac = p / PHASES;
    let sum = 0;
    for (let j = 0; j < width; j++) {
      // Tap j weighs input sample (i0 - half + 1 + j) for an output at i0 + frac.
      const x = j - half + 1 - frac;
      const arg = 2 * cutoff * x;
      const sinc = arg === 0 ? 1 : Math.sin(Math.PI * arg) / (Math.PI * arg);
      const r = x / half;
      const win = Math.abs(r) >= 1 ? 0 : bessel0(beta * Math.sqrt(1 - r * r)) / norm;
      const h = 2 * cutoff * sinc * win;
      table[p * width + j] = h;
      sum += h;
    }
    // Unity gain at DC for every phase.
    for (let j = 0; j < width; j++) table[p * width + j] /= sum;
  }
  const k = { half, table };
  kernels.set(key, k);
  return k;
}

/** Anti-aliased sample-rate conversion (Kaiser-windowed sinc, polyphase). Streams: call
 *  `process` with any block size; the output does not depend on how the input is split. */
export class Resampler {
  readonly step: number;
  /** Input samples the filter looks ahead: the newest ones wait for the next block. */
  readonly latency: number;
  private readonly inRate: number;
  private readonly outRate: number;
  private readonly half: number;
  private readonly width: number;
  private readonly table: Float32Array;
  private readonly buf: Float32Array;
  private len: number;
  /** Position of the next output sample in `buf`, in 1/outRate input samples: integers, so
   *  the result never depends on how the input was split. */
  private t: number;

  /** `maxBlock`: the largest input block `process` will get. */
  constructor(inRate: number, outRate = OUT_RATE, maxBlock = 1024) {
    const k = kernel(inRate, outRate);
    if (!Number.isInteger(inRate) || !Number.isInteger(outRate) || inRate <= 0 || outRate <= 0) {
      throw new RangeError('sample rates must be positive integers');
    }
    this.inRate = inRate;
    this.outRate = outRate;
    this.step = inRate / outRate;
    this.half = k.half;
    this.latency = k.half;
    this.width = 2 * k.half;
    this.table = k.table;
    this.buf = new Float32Array(this.width + maxBlock + 4);
    // History of zeros before the first sample, which sits at index `half`.
    this.len = this.half;
    this.t = this.half * outRate;
  }

  /** Most output samples one `process` call of `n` input samples can give. */
  maxOut(n: number): number {
    return Math.ceil(n / this.step) + 2;
  }

  /** Converts `input[0..n)`, writes to `out` from 0, returns the count written. */
  process(input: Float32Array, n: number, out: Float32Array): number {
    const { buf, table, half, width, inRate, outRate } = this;
    if (n > buf.length - this.len) n = buf.length - this.len;
    buf.set(n === input.length ? input : input.subarray(0, n), this.len);
    this.len += n;
    let written = 0;
    let t = this.t;
    while (Math.floor(t / outRate) + half < this.len && written < out.length) {
      const i0 = Math.floor(t / outRate);
      const pos = ((t - i0 * outRate) / outRate) * PHASES;
      const p = Math.floor(pos);
      const mix = pos - p;
      const base = i0 - half + 1;
      const row = p * width;
      let acc = 0;
      if (mix === 0) {
        for (let j = 0; j < width; j++) acc += buf[base + j] * table[row + j];
      } else {
        const next = row + width;
        for (let j = 0; j < width; j++) {
          const h = table[row + j] + mix * (table[next + j] - table[row + j]);
          acc += buf[base + j] * h;
        }
      }
      out[written++] = acc;
      t += inRate;
    }
    // Keep only the history the next outputs need.
    const drop = Math.max(0, Math.floor(t / outRate) - half + 1);
    if (drop > 0) {
      buf.copyWithin(0, drop, this.len);
      this.len -= drop;
      t -= drop * outRate;
    }
    this.t = t;
    return written;
  }
}

/** Averages the channels of one block into `out` (mono). Returns the block length. */
export function downmix(channels: Float32Array[], out: Float32Array): number {
  const c = channels.length;
  if (c === 0) return 0;
  const n = Math.min(channels[0].length, out.length);
  if (c === 1) {
    out.set(n === channels[0].length ? channels[0] : channels[0].subarray(0, n));
    return n;
  }
  for (let i = 0; i < n; i++) {
    let s = 0;
    for (let k = 0; k < c; k++) s += channels[k][i];
    out[i] = s / c;
  }
  return n;
}

/** -1..1 float to signed 16-bit, clamped; NaN becomes 0. */
export function toPcm16(x: number): number {
  if (!(x === x)) return 0;
  const v = Math.round(x * 32_767);
  return v > 32_767 ? 32_767 : v < -32_768 ? -32_768 : v;
}

/** Packs PCM16 into fixed frames from a pool of buffers handed back after sending. A frame
 *  that finds the pool empty is dropped and counted: never an allocation. */
export class Packer {
  readonly frame: number;
  dropped = 0;
  private readonly pool: Int16Array[] = [];
  private cur: Int16Array | null;
  private fill = 0;
  private skipping = false;

  constructor(frame: number, pool: number) {
    this.frame = frame;
    for (let i = 0; i < pool; i++) this.pool.push(new Int16Array(frame));
    this.cur = this.pool.pop() ?? null;
  }

  /** A buffer is back from the main thread. */
  give(buf: Int16Array): void {
    if (buf.length !== this.frame) return;
    if (this.cur) return void this.pool.push(buf);
    this.cur = buf;
    if (this.skipping) {
      // The frame being skipped is lost; the next one starts clean.
      this.skipping = false;
      this.fill = 0;
      this.dropped++;
    }
  }

  /** Adds samples; `full(frame, index)` gets each completed frame and the index in `samples`
   *  just after its last sample. */
  push(samples: Float32Array, n: number, full: (frame: Int16Array, end: number) => void): void {
    for (let i = 0; i < n; i++) {
      if (!this.cur) {
        // No buffer: drop a whole frame's worth, then try again.
        if (!this.skipping) {
          this.skipping = true;
          this.fill = 0;
        }
        if (++this.fill === this.frame) {
          this.fill = 0;
          this.dropped++;
          this.cur = this.pool.pop() ?? null;
          this.skipping = false;
        }
        continue;
      }
      this.cur[this.fill++] = toPcm16(samples[i]);
      if (this.fill === this.frame) {
        const done = this.cur;
        this.fill = 0;
        this.cur = this.pool.pop() ?? null;
        full(done, i + 1);
      }
    }
  }
}
