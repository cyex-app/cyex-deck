// V115-08 What Discover keeps while the app runs, so leaving it (a stream opened from a card)
// and coming back shows the same list at the same spot at once. Keyed by what the list shows
// (the place and its filters); the oldest goes when there are too many, and all of it on another
// sign-in. A list that is let go forgets its scroll spot too, so it starts at the top again
// instead of chasing a spot pages down. Rules: listCache.ts.

import { untrack } from 'svelte';
import { SvelteMap } from 'svelte/reactivity';

import type { Category } from '../../ipc/bindings/Category';
import type { ClipPeriod } from '../../ipc/bindings/ClipPeriod';
import type { ClipSort } from '../../ipc/bindings/ClipSort';
import type { Page } from '../../ipc/bindings/Page';
import { accounts } from '../../lib/accounts.svelte';
import { forgetScroll } from '../../lib/keepScroll';
import { MAX_LISTS, MAX_PAGES, Recent, accountKey, isFresh } from './listCache';
import { Paged } from './paged.svelte';

/** The scroll spot of what `key` shows (keepScroll). */
export const spotKey = (key: string) => `discover:${key}`;

interface Kept<V> {
  /** The spot key it goes with. */
  spot: string;
  value: V;
  /** Loaded or refreshed then (ms). */
  at: number;
}

const letGo = (_key: string, kept: { spot: string }) => forgetScroll(kept.spot);

type AnyList = Paged<{ id: string }>;
/** Each key holds one list type, which its component reads back. */
const lists = new Recent<Kept<AnyList>>(MAX_LISTS, letGo);
const pages = new Recent<Kept<unknown>>(MAX_PAGES, letGo);
/** A category page's head (box art, viewers), by slug. Reactive: a refresh updates it in place. */
const categories = new SvelteMap<string, Category>();
let followed: { account: string; items: Category[]; at: number } | null = null;
let owner: string | null = null;

/** Another sign-in (or sign-out) lets go of everything: Discover can answer differently. */
function checkOwner(): void {
  // Read untracked: an effect that asks for a kept list doesn't run again for every account change.
  const now = untrack(() => accountKey(accounts.list));
  if (owner !== null && owner !== now) dropAll();
  owner = now;
}

export function dropAll(): void {
  lists.clear();
  pages.clear();
  categories.clear();
  followed = null;
}

/** The paged list for `key`: the kept one (its cards refreshed in the background when it's
 *  stale), or a new one loading its first page. `fresh`: always a new one (a filter changed). */
export function keptList<T extends { id: string }>(
  key: string,
  load: (after: string | null) => Promise<Page<T>>,
  fresh = false,
): Paged<T> {
  checkOwner();
  const kept = fresh ? undefined : lists.get(key);
  // Nothing worth keeping (an empty answer or a failed first page) loads again.
  if (kept && (kept.value.items.length || kept.value.loading)) {
    const list = kept.value as unknown as Paged<T>;
    list.setLoad(load);
    if (!list.loading && !isFresh(list.at, Date.now())) void list.refresh();
    return list;
  }
  const spot = spotKey(key);
  forgetScroll(spot);
  const list = new Paged<T>(load);
  lists.set(key, { spot, value: list as unknown as AnyList, at: 0 });
  void list.reset();
  return list;
}

/** A kept page (search results, clips, a team), or undefined; it's the most recent now. */
export function keptPage<V>(key: string): { value: V; fresh: boolean } | undefined {
  checkOwner();
  const kept = pages.get(key) as Kept<V> | undefined;
  return kept && { value: kept.value, fresh: isFresh(kept.at, Date.now()) };
}

/** Keeps a page under `key`, with the scroll spot `spot` (a key of the place it shows on).
 *  `loaded`: false for an update of what's kept (more results), which keeps its age. */
export function keepPage<V>(key: string, spot: string, value: V, loaded = true): void {
  checkOwner();
  const was = pages.get(key);
  pages.set(key, { spot: spotKey(spot), value, at: loaded || !was ? Date.now() : was.at });
}

/** A page with nothing kept starts at the top. */
export function newPage(spot: string): void {
  forgetScroll(spotKey(spot));
}

/** The category's head as last loaded. */
export function categoryHead(slug: string): Category | undefined {
  return categories.get(slug);
}

export function keepCategoryHead(c: Category): void {
  categories.delete(c.slug);
  categories.set(c.slug, c);
  // A few more than the lists, so every kept category page has its head.
  for (const slug of categories.keys()) {
    if (categories.size <= MAX_LISTS * 2) break;
    categories.delete(slug);
  }
}

/** The categories `account` follows, as last loaded. */
export function keptFollowed(account: string): { items: Category[]; fresh: boolean } | undefined {
  checkOwner();
  return followed?.account === account ? { items: followed.items, fresh: isFresh(followed.at, Date.now()) } : undefined;
}

export function keepFollowed(account: string, items: Category[], loaded = true): void {
  followed = { account, items, at: loaded || followed?.account !== account ? Date.now() : followed.at };
}

/** V115-08 The time and order picked for a category's clips (or the trending ones: ''), for the session. */
const clipChoices = new Map<string, { period: ClipPeriod; sort: ClipSort }>();

export function clipChoice(slug: string): { period: ClipPeriod; sort: ClipSort } {
  return clipChoices.get(slug) ?? { period: 'week', sort: 'views' };
}

export function keepClipChoice(slug: string, choice: { period: ClipPeriod; sort: ClipSort }): void {
  clipChoices.delete(slug);
  clipChoices.set(slug, choice);
  for (const k of clipChoices.keys()) {
    if (clipChoices.size <= 50) break;
    clipChoices.delete(k);
  }
}

/** Refresh: what `spot` shows is let go (and its scroll spot), so it loads again from the top. */
export function dropSpot(spot: string): void {
  const s = spotKey(spot);
  lists.deleteWhere((_k, kept) => kept.spot === s);
  pages.deleteWhere((_k, kept) => kept.spot === s);
  if (spot === 'categories') followed = null;
  forgetScroll(s);
}
