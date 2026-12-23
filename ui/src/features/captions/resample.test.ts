import assert from 'node:assert/strict';
import { test } from 'node:test';

import { downmix, OUT_RATE, Packer, Resampler, toPcm16 } from './resample.ts';

function sine(rate: number, hz: number, seconds: number, amp = 0.5): Float32Array {
  const n = Math.round(rate * seconds), x = new Float32Array(n);
  for (let i = 0; i < n; i++) x[i] = amp * Math.sin((2 * Math.PI * hz * i) / rate);
  return x;
}

/** Feeds `x` in blocks, then `latency` zeros so the samples the filter looks ahead for come out
 *  too (capture never needs that flush: the stream goes on). */
function run(r: Resampler, input: Float32Array, block: number): Float32Array {
  const x = new Float32Array(input.length + r.latency);
  x.set(input);
  const out: number[] = [], tmp = new Float32Array(r.maxOut(block));
  for (let i = 0; i < x.length; i += block) {
    const part = x.subarray(i, Math.min(x.length, i + block));
    const n = r.process(part, part.length, tmp);
    for (let k = 0; k < n; k++) out.push(tmp[k]);
  }
  return Float32Array.from(out);
}

/** RMS of the middle, away from the filter's start-up. */
function rms(x: Float32Array): number {
  const a = Math.floor(x.length * 0.2), b = Math.floor(x.length * 0.8);
  let s = 0;
  for (let i = a; i < b; i++) s += x[i] * x[i];
  return Math.sqrt(s / (b - a));
}

const db = (r: number) => 20 * Math.log10(r);

/** Amplitude at `hz` (single-bin DFT over the middle). */
function tone(x: Float32Array, rate: number, hz: number): number {
  const a = Math.floor(x.length * 0.2), b = Math.floor(x.length * 0.8);
  let re = 0, im = 0;
  for (let i = a; i < b; i++) {
    re += x[i] * Math.cos((2 * Math.PI * hz * i) / rate);
    im -= x[i] * Math.sin((2 * Math.PI * hz * i) / rate);
  }
  return (2 * Math.hypot(re, im)) / (b - a);
}

test('R1 48 kHz to 16 kHz keeps a 1 kHz tone and its level', () => {
  const x = sine(48_000, 1_000, 2);
  const y = run(new Resampler(48_000), x, 128);
  assert.ok(Math.abs(y.length - x.length / 3) <= 1, `length ${y.length}`);
  assert.ok(Math.abs(db(rms(y) / rms(x))) < 0.5, `level ${db(rms(y) / rms(x))} dB`);
  assert.ok(Math.abs(db(tone(y, OUT_RATE, 1_000) / 0.5)) < 0.5);
});

test('R2 48 kHz to 16 kHz removes a 12 kHz tone instead of folding it to 4 kHz', () => {
  const y = run(new Resampler(48_000), sine(48_000, 12_000, 2), 128);
  const alias = tone(y, OUT_RATE, 4_000);
  assert.ok(db(alias / 0.5) < -60, `alias ${db(alias / 0.5)} dB`);
  assert.ok(db(rms(y) / (0.5 / Math.SQRT2)) < -60, `left ${db(rms(y) / (0.5 / Math.SQRT2))} dB`);
});

test('R3 44.1 kHz to 16 kHz: level kept, no drift over 10 s in 128-sample blocks', () => {
  const x = sine(44_100, 1_000, 10);
  const y = run(new Resampler(44_100), x, 128);
  const expected = (x.length * 16_000) / 44_100;
  assert.ok(Math.abs(y.length - expected) <= 1, `length ${y.length} vs ${expected}`);
  assert.ok(Math.abs(db(tone(y, OUT_RATE, 1_000) / 0.5)) < 0.5);
});

test('R4 the output does not depend on the block size', () => {
  const x = sine(44_100, 3_000, 1);
  const a = run(new Resampler(44_100, OUT_RATE, 1 << 16), x, x.length);
  const b = run(new Resampler(44_100), x, 128);
  const c = run(new Resampler(44_100), x, 77);
  assert.deepEqual(b, a);
  assert.deepEqual(c, a);
});

test('R5 downmix averages channels; PCM16 clamps and drops NaN', () => {
  const out = new Float32Array(4);
  assert.equal(downmix([Float32Array.of(1, 0, -1, 0.5), Float32Array.of(0, 0, -1, -0.5)], out), 4);
  assert.deepEqual([...out], [0.5, 0, -1, 0]);
  assert.equal(downmix([], out), 0);
  assert.equal(toPcm16(2), 32_767);
  assert.equal(toPcm16(-2), -32_768);
  assert.equal(toPcm16(Number.NaN), 0);
  assert.equal(toPcm16(0.5), 16_384);
});

test('R6 frames are exact, reuse the pool, and a dry pool drops whole frames', () => {
  const p = new Packer(4, 2);
  const got: { frame: Int16Array; end: number }[] = [];
  const data = Float32Array.from({ length: 10 }, (_, i) => i / 32_767);
  p.push(data, 10, (frame, end) => got.push({ frame, end }));
  assert.equal(got.length, 2);
  assert.deepEqual([...got[0].frame], [0, 1, 2, 3]);
  assert.equal(got[0].end, 4);
  assert.deepEqual([...got[1].frame], [4, 5, 6, 7]);
  // Both buffers are out: the next 4 samples (8, 9 + two more) are a dropped frame.
  p.push(Float32Array.of(0, 0), 2, (frame, end) => got.push({ frame, end }));
  assert.equal(p.dropped, 1);
  p.give(got[0].frame);
  p.push(Float32Array.from([1, 2, 3, 4].map((v) => v / 32_767)), 4, (frame, end) => got.push({ frame, end }));
  assert.equal(got.length, 3);
  assert.equal(got[2].frame, got[0].frame, 'the same buffer, no new one');
  assert.deepEqual([...got[2].frame], [1, 2, 3, 4]);
  p.give(new Int16Array(3));
  assert.equal(p.dropped, 1, 'a wrong-size buffer is ignored');
});
