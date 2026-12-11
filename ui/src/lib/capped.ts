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
      out.push(k);
    }
    for (const k of out) this.order.delete(k);
    return out;
  }

  delete(key: K): void {
    this.order.delete(key);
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
