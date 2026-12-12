// L1 Maps that live as long as the window but grow with what the user opens (channels,
// tiles): kept to a cap, oldest use out first. A Map keeps insertion order, so a use
// moves the key to the end.

/** Sets `key` as the newest entry, then drops the oldest past `max`. */
export function setCapped<K, V>(map: Map<K, V>, key: K, value: V, max: number): void {
  map.delete(key);
  map.set(key, value);
  dropOldest(map, max);
}

/** The value of `key`, marked as used now. */
export function useCapped<K, V>(map: Map<K, V>, key: K): V | undefined {
  if (!map.has(key)) return undefined;
  const v = map.get(key) as V;
  map.delete(key);
  map.set(key, v);
  return v;
}

/** Drops the oldest entries until at most `max` are left. */
export function dropOldest<K, V>(map: Map<K, V>, max: number): void {
  let extra = map.size - Math.max(0, max);
  if (extra <= 0) return;
  for (const k of map.keys()) {
    map.delete(k);
    if (--extra <= 0) break;
  }
}

/** Drops the entries `stale` says are too old. */
export function dropStale<K, V>(map: Map<K, V>, stale: (v: V) => boolean): void {
  for (const [k, v] of map) if (stale(v)) map.delete(k);
}

/** A Map that keeps at most `max` entries; each set makes its key the newest. */
export class CappedMap<K, V> extends Map<K, V> {
  private readonly max: number;

  constructor(max: number) {
    super();
    this.max = max;
  }

  override set(key: K, value: V): this {
    super.delete(key);
    super.set(key, value);
    dropOldest(this, this.max);
    return this;
  }
}

/** V114 Keys in order of last use, at most `max`: `use` returns the ones it pushed out, oldest first,
 *  so a store drops everything it keeps for them (a value map plus its "asked" and "loading" sets). */
export class Recent<K> {
  private readonly order = new Set<K>();
  private readonly max: number;
  /** V114-M41 Keys a mounted view holds, with how many hold each: never pushed out. */
  private readonly holds = new Map<K, number>();

  constructor(max: number) {
    this.max = max;
  }

  get size(): number {
    return this.order.size;
  }

  use(key: K): K[] {
    this.order.delete(key);
    this.order.add(key);
    const out: K[] = [];
    for (const k of this.order) {
      if (this.order.size - out.length <= this.max) break;
      if (k !== key && !this.holds.has(k)) out.push(k);
    }
    for (const k of out) this.order.delete(k);
    return out;
  }

  /** V114-M41 Keeps `key` until the returned function runs (once per hold; more runs do nothing).
   *  Held keys can take the count past `max`; the next `use` after the last release trims it. */
  hold(key: K): () => void {
    this.holds.set(key, (this.holds.get(key) ?? 0) + 1);
    let done = false;
    return () => {
      if (done) return;
      done = true;
      const n = (this.holds.get(key) ?? 1) - 1;
      if (n > 0) this.holds.set(key, n);
      else this.holds.delete(key);
    };
  }

  delete(key: K): void {
    this.order.delete(key);
  }
}

/** V114-M40 Keys by last read, for a cache a render reads. A read only notes the time; adding a key
 *  hands back the ones to drop: past `max`, least recently read first, and never one read within
 *  `keepMs`. A key a view still draws is read whenever that view draws, so a view drawing more keys
 *  than `max` doesn't drop them, ask again, redraw and drop again in a loop. */
export class LastRead<K> {
  private readonly at = new Map<K, number>();
  private readonly max: number;
  private readonly keepMs: number;

  constructor(max: number, keepMs: number) {
    this.max = max;
    this.keepMs = keepMs;
  }

  get size(): number {
    return this.at.size;
  }

  has(key: K): boolean {
    return this.at.has(key);
  }

  /** Notes a read of a key already added. */
  read(key: K, now: number): void {
    if (this.at.has(key)) this.at.set(key, now);
  }

  add(key: K, now: number): K[] {
    this.at.set(key, now);
    const extra = this.at.size - this.max;
    if (extra <= 0) return [];
    const idle: [K, number][] = [];
    for (const [k, t] of this.at) if (now - t >= this.keepMs) idle.push([k, t]);
    idle.sort((a, b) => a[1] - b[1]);
    const out = idle.slice(0, extra).map(([k]) => k);
    for (const k of out) this.at.delete(k);
    return out;
  }

  delete(key: K): void {
    this.at.delete(key);
  }
}

/** V114 A Set that keeps at most `max` keys; an add makes its key the newest. */
export class CappedSet<K> extends Set<K> {
  private readonly max: number;

  constructor(max: number) {
    super();
    this.max = max;
  }

  override add(key: K): this {
    super.delete(key);
    super.add(key);
    let extra = this.size - Math.max(0, this.max);
    if (extra > 0)
      for (const k of this.keys()) {
        super.delete(k);
        if (--extra <= 0) break;
      }
    return this;
  }
}
