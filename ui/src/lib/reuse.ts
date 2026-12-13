// V115-H3 A refresh that hands back what was there keeps the old objects, so nothing that shows
// them runs again. Plain data from IPC only (objects, arrays, strings, numbers, null). Pure.

/** Structural equality of plain data. */
export function same(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  if (typeof a !== 'object' || typeof b !== 'object' || a === null || b === null) return false;
  if (Array.isArray(a)) {
    if (!Array.isArray(b) || a.length !== b.length) return false;
    for (let i = 0; i < a.length; i++) if (!same(a[i], b[i])) return false;
    return true;
  }
  if (Array.isArray(b)) return false;
  const ka = Object.keys(a);
  if (ka.length !== Object.keys(b).length) return false;
  for (const k of ka) {
    if (!Object.hasOwn(b, k) || !same((a as Record<string, unknown>)[k], (b as Record<string, unknown>)[k])) return false;
  }
  return true;
}

/** `next` with each item that equals the old one of its key swapped for the old one; `prev`
 *  itself when nothing changed at all (same items, same order). */
export function reuseList<T>(prev: readonly T[] | null, next: T[], key: (t: T) => string): T[] {
  if (!prev?.length) return next;
  const old = new Map(prev.map((t) => [key(t), t]));
  let changed = prev.length !== next.length;
  const out = next.map((t, i) => {
    const was = old.get(key(t));
    const keep = was !== undefined && same(was, t) ? was : t;
    if (keep !== prev[i]) changed = true;
    return keep;
  });
  return changed ? out : (prev as T[]);
}

/** `prev` when `next` holds the same keys and equal values, else `next`. */
export function reuseMap<K, V>(prev: ReadonlyMap<K, V>, next: ReadonlyMap<K, V>): ReadonlyMap<K, V> {
  if (prev.size !== next.size) return next;
  for (const [k, v] of next) {
    if (!prev.has(k) || !same(prev.get(k), v)) return next;
  }
  return prev;
}
