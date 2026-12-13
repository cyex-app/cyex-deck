// V115-08 Discover keeps what you leave for the session, so coming back shows exactly what was
// there: the pages loaded, the cursor, the end or the error. The pure parts: a small cache that
// lets the oldest go, the staleness rule and the refresh that updates cards where they are.
// Plain TS, so it's tested without Svelte.

import { same } from '../../lib/reuse.ts';

/** Paged lists kept (streams, a category's streams, categories); the oldest goes first. */
export const MAX_LISTS = 6;
/** Search results, clips, a team's page. Apart from the lists, so typing a search can't push them out. */
export const MAX_PAGES = 6;
/** The most a paged list loads, and so keeps. */
export const MAX_ITEMS = 2000;
/** Back within this, a list shows as it was left; later, its cards are refreshed in the background. */
export const FRESH_MS = 120_000;
/** A background refresh reads at most this many pages from the top. */
export const MAX_REFRESH_PAGES = 5;

/** Most recent last; `gone` hears of each entry that is let go (evicted, deleted or cleared). */
export class Recent<V> {
  private readonly map = new Map<string, V>();
  private readonly cap: number;
  private readonly gone?: (key: string, value: V) => void;

  constructor(cap: number, gone?: (key: string, value: V) => void) {
    this.cap = cap;
    this.gone = gone;
  }

  get size(): number {
    return this.map.size;
  }

  /** The entry, now the most recent. */
  get(key: string): V | undefined {
    const v = this.map.get(key);
    if (v !== undefined) {
      this.map.delete(key);
      this.map.set(key, v);
    }
    return v;
  }

  set(key: string, value: V): void {
    this.map.delete(key);
    this.map.set(key, value);
    while (this.map.size > this.cap) {
      const [oldest, v] = this.map.entries().next().value as [string, V];
      this.map.delete(oldest);
      this.gone?.(oldest, v);
    }
  }

  delete(key: string): void {
    const v = this.map.get(key);
    if (v === undefined) return;
    this.map.delete(key);
    this.gone?.(key, v);
  }

  /** Lets go of every entry `drop` picks. */
  deleteWhere(drop: (key: string, value: V) => boolean): void {
    for (const [k, v] of [...this.map]) if (drop(k, v)) this.delete(k);
  }

  clear(): void {
    this.deleteWhere(() => true);
  }

  keys(): string[] {
    return [...this.map.keys()];
  }
}

/** Shown untouched when it was loaded less than `ms` ago. Never loaded (0) or a clock that went back: stale. */
export function isFresh(at: number, now: number, ms = FRESH_MS): boolean {
  const age = now - at;
  return at > 0 && age >= 0 && age < ms;
}

/** `shown` with each item that `fresh` has too swapped for its new version, in the same places;
 *  nothing added, moved or dropped (a stream that ended stays until the list is loaded again).
 *  `keep(old, next)` false leaves an item as it was. `shown` itself when nothing changed. */
export function refreshInPlace<T>(
  shown: readonly T[],
  fresh: readonly T[],
  key: (t: T) => string,
  keep: (old: T, next: T) => boolean = () => true,
): T[] {
  if (!shown.length || !fresh.length) return shown as T[];
  const next = new Map(fresh.map((t) => [key(t), t]));
  let changed = false;
  const out = shown.map((t) => {
    const n = next.get(key(t));
    if (n === undefined || n === t || same(n, t) || !keep(t, n)) return t;
    changed = true;
    return n;
  });
  return changed ? out : (shown as T[]);
}

/** `prev` with the entries of `fresh` whose key `has` (items still listed) that differ; `prev` itself when none do. */
export function mergeInPlace<V>(
  prev: Readonly<Record<string, V>>,
  fresh: Readonly<Record<string, V>> | undefined,
  has: (key: string) => boolean,
): Record<string, V> {
  let out: Record<string, V> | null = null;
  for (const [k, v] of Object.entries(fresh ?? {})) {
    if (!has(k) || same(prev[k], v)) continue;
    out ??= { ...prev };
    out[k] = v;
  }
  return out ?? (prev as Record<string, V>);
}

/** Who Discover answers for: the default account and which accounts can page. Another value
 *  means another sign-in, so what was kept is let go. */
export function accountKey(list: readonly { userId: string; isDefault: boolean; features: readonly string[] }[]): string {
  return list
    .map((a) => `${a.userId}${a.isDefault ? '*' : ''}${a.features.includes('follow') ? '+' : ''}`)
    .sort()
    .join(',');
}
