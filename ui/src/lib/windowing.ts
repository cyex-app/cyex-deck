// V115-H1 Maths for a windowed list or auto-fill grid inside a page that scrolls: which rows to
// build and how much space stands in for the rest. Rows can differ in height by "rank" (a card
// with a category line and tags is taller); a row is as tall as its highest-ranked item, as in
// CSS grid. Pure, so it's tested without a DOM.

/** Rows from `first` to `last`, inclusive; `last < first` when none. */
export interface Span {
  first: number;
  last: number;
}

export const NONE: Span = { first: 0, last: -1 };

/** Columns of `repeat(auto-fill, minmax(min, 1fr))` in `width` with `gap`, as CSS counts them. */
export function autoFill(width: number, min: number, gap: number): number {
  if (!(min > 0) || !(width > 0)) return 1;
  return Math.max(1, Math.floor((width + gap) / (min + gap) + 1e-6));
}

/** How many tracks a resolved `grid-template-columns` has ("250px 250px 250px" is 3). */
export function trackCount(template: string): number {
  const tracks = template
    .replace(/\[[^\]]*\]/g, ' ')
    .trim()
    .split(/\s+/)
    .filter((t) => t && t !== 'none');
  return Math.max(1, tracks.length);
}

/** The rank of every row: the highest `rank(i)` among its items. */
export function rowRanks(count: number, cols: number, rank: (i: number) => number): Int32Array {
  const c = Math.max(1, cols);
  const out = new Int32Array(Math.ceil(Math.max(0, count) / c));
  for (let i = 0; i < count; i++) {
    const r = Math.floor(i / c);
    const k = rank(i);
    if (i % c === 0 || k > out[r]) out[r] = k;
  }
  return out;
}

/** A row's height: the one measured for its rank, else the tallest measured, else `estimate`. */
export function heightFor(known: Readonly<Record<number, number>>, rank: number, estimate: number): number {
  const exact = known[rank];
  if (exact !== undefined) return exact;
  let most = 0;
  for (const h of Object.values(known)) most = Math.max(most, h);
  return most || estimate;
}

/** Where each row starts, plus one entry past the end: `tops[r]` is the height of the rows
 *  above `r` and their gaps, so the whole list is `tops[rows] - gap` tall (no gap after the last). */
export function rowTops(ranks: ArrayLike<number>, height: (rank: number) => number, gap: number): Float64Array {
  const tops = new Float64Array(ranks.length + 1);
  for (let r = 0; r < ranks.length; r++) tops[r + 1] = tops[r] + height(ranks[r]) + gap;
  return tops;
}

/** The whole list's height. */
export function totalHeight(tops: Float64Array, gap: number): number {
  const rows = tops.length - 1;
  return rows > 0 ? Math.max(0, tops[rows] - gap) : 0;
}

/** Rows that reach into `from`..`to` (list coordinates, overscan already added). */
export function visibleRows(tops: Float64Array, gap: number, from: number, to: number): Span {
  const rows = tops.length - 1;
  if (rows <= 0 || to <= from) return NONE;
  // The first row whose bottom is below `from`.
  let lo = 0;
  let hi = rows;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (tops[mid + 1] - gap > from) hi = mid;
    else lo = mid + 1;
  }
  const first = lo;
  // The last row whose top is above `to`.
  lo = 0;
  hi = rows;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (tops[mid] < to) lo = mid + 1;
    else hi = mid;
  }
  const last = lo - 1;
  return last < first ? NONE : { first, last };
}

/** Space above and below the built rows, so the list keeps its full height. */
export function spacers(tops: Float64Array, gap: number, span: Span): { above: number; below: number } {
  const rows = tops.length - 1;
  if (span.last < span.first || rows <= 0) return { above: totalHeight(tops, gap), below: 0 };
  return { above: tops[span.first], below: Math.max(0, tops[rows] - tops[span.last + 1]) };
}

/** Item indexes `[start, end)` of a span of rows. */
export function itemRange(span: Span, cols: number, count: number): [number, number] {
  if (span.last < span.first) return [0, 0];
  const c = Math.max(1, cols);
  return [Math.min(count, span.first * c), Math.min(count, (span.last + 1) * c)];
}

/** Row heights after a batch of measurements. A rank whose height changed means the width, zoom
 *  or font changed for every row: only this batch is kept (the rows on screen all report at
 *  once), the rest is measured again as it comes into view. `known` itself when nothing changed. */
export function learn(known: Readonly<Record<number, number>>, fresh: Readonly<Record<number, number>>): Readonly<Record<number, number>> {
  let added = false;
  for (const [r, h] of Object.entries(fresh)) {
    const was = known[Number(r)];
    if (was === undefined) added = true;
    // Sub-pixel noise is no change.
    else if (Math.abs(was - h) > 0.5) return { ...fresh };
  }
  return added ? { ...known, ...fresh } : known;
}
