// V114-35 The balance chart in the points menu: the samples Rust kept, plus now, as one line.

export interface Chart {
  /** An SVG path in a `width`×`height` box. */
  d: string;
  lo: number;
  hi: number;
  /** Unix ms of the first and the last point. */
  from: number;
  to: number;
}

export const WIDTH = 240;
export const HEIGHT = 44;
const PAD = 3;

/** The line for `samples` (`[unix ms, balance]`, oldest first) ending in `now` at `balance`.
 * `null` with fewer than two points or a span under a minute: nothing worth drawing. */
export function chartOf(samples: readonly [number, number][], now: number, balance: number | null): Chart | null {
  const pts = samples.filter(([t, b]) => Number.isFinite(t) && Number.isFinite(b)).map(([t, b]) => [t, b] as [number, number]);
  if (balance !== null && (pts.length === 0 || pts[pts.length - 1][0] < now)) pts.push([now, balance]);
  if (pts.length < 2) return null;
  const t0 = pts[0][0];
  const t1 = pts[pts.length - 1][0];
  if (t1 - t0 < 60_000) return null;
  const values = pts.map((p) => p[1]);
  const lo = Math.min(...values);
  const hi = Math.max(...values);
  const x = (t: number) => PAD + ((t - t0) / (t1 - t0)) * (WIDTH - 2 * PAD);
  // A flat balance sits in the middle instead of on the floor.
  const y = (v: number) => (hi === lo ? HEIGHT / 2 : HEIGHT - PAD - ((v - lo) / (hi - lo)) * (HEIGHT - 2 * PAD));
  const d = pts.map(([t, v], i) => `${i ? 'L' : 'M'}${x(t).toFixed(1)},${y(v).toFixed(1)}`).join('');
  return { d, lo, hi, from: t0, to: t1 };
}
