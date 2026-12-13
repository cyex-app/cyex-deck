// A list Twitch hands out a page at a time (1.7). Later pages need a GQL sign-in.
// V115-08 Discover keeps these for the session (cache.svelte.ts): `at` says how old the list is,
// and `refresh` brings its cards up to date where they are, in the background.

import type { ContentLabel } from '../../ipc/bindings/ContentLabel';
import type { Page } from '../../ipc/bindings/Page';
import { accounts } from '../../lib/accounts.svelte';
import { errorText } from '../../lib/errors';
import { latest } from '../../lib/latest';
import { MAX_ITEMS, MAX_REFRESH_PAGES, mergeInPlace, refreshInPlace } from './listCache';

export class Paged<T extends { id: string }> {
  items = $state.raw<T[]>([]);
  cursor = $state<string | null>(null);
  loading = $state(false);
  error = $state<string | null>(null);
  /** V114-28 Content labels of the streams listed, by channel id. */
  labels = $state.raw<Record<string, ContentLabel[]>>({});
  /** V115-08 When the first page last came in or the cards were last refreshed (ms); 0: not yet. */
  at = 0;
  /** V115-08 Pages loaded. */
  private pages = 0;
  private refreshing = false;
  /** A reset starts a new list, so answers to an older one are dropped. */
  private readonly runs = latest();

  constructor(private load: (after: string | null) => Promise<Page<T>>) {}

  /** Signed out, Twitch serves only the first page. */
  get canPage(): boolean {
    return accounts.list.some((a) => a.features.includes('follow'));
  }

  /** V115-08 A kept list shown again: later pages are read with the filters as they are now. */
  setLoad(load: (after: string | null) => Promise<Page<T>>): void {
    this.load = load;
  }

  async reset(load?: (after: string | null) => Promise<Page<T>>): Promise<void> {
    if (load) this.load = load;
    const run = this.runs.begin();
    this.items = [];
    this.labels = {};
    this.cursor = null;
    this.error = null;
    this.at = 0;
    this.pages = 0;
    await this.fetch(run, null);
  }

  async more(): Promise<void> {
    if (!this.cursor || this.loading || !this.canPage) return;
    // V110-F84 After a failed page the cursor stays: a click on Retry asks for that page again.
    this.error = null;
    await this.fetch(this.runs.peek(), this.cursor);
  }

  /** V115-08 The cards already listed, brought up to date in place from the first pages again:
   *  nothing added, moved or dropped, no spinner, a failure changes nothing. The list's own
   *  paging goes on from its cursor. */
  async refresh(): Promise<void> {
    if (this.refreshing || !this.items.length) return;
    this.refreshing = true;
    const run = this.runs.peek();
    // A refresh that fails isn't tried again at every return.
    this.at = Date.now();
    try {
      let after: string | null = null;
      for (let i = 0; i < Math.min(Math.max(1, this.pages), MAX_REFRESH_PAGES); i++) {
        const page: Page<T> = await this.load(after);
        if (!run()) return;
        this.items = refreshInPlace(this.items, page.items, (x) => x.id);
        const ids = new Set(this.items.map((x) => x.id));
        this.labels = mergeInPlace(this.labels, page.labels, (id) => ids.has(id));
        after = page.cursor;
        if (!after || !this.canPage) break;
      }
    } catch {
      // Stale counts are fine until the next refresh.
    } finally {
      this.refreshing = false;
    }
  }

  private async fetch(run: () => boolean, after: string | null): Promise<void> {
    this.loading = true;
    try {
      const page = await this.load(after);
      if (!run()) return;
      const seen = new Set(this.items.map((x) => x.id));
      this.items = [...this.items, ...page.items.filter((x) => !seen.has(x.id) && seen.add(x.id))];
      this.cursor = page.cursor;
      if (page.labels && Object.keys(page.labels).length) this.labels = { ...this.labels, ...page.labels };
      this.pages++;
      if (!after) this.at = Date.now();
      // V115-08 Kept for the session, so it stops growing here.
      if (this.items.length >= MAX_ITEMS) {
        this.items = this.items.slice(0, MAX_ITEMS);
        this.cursor = null;
      }
    } catch (e) {
      if (!run()) return;
      this.error = errorText(e);
    } finally {
      if (run()) this.loading = false;
    }
  }
}

/** Calls `fn` when the element scrolls near view, e.g. to load the next page. */
export function nearView(node: HTMLElement, fn: () => void) {
  let callback = fn;
  const io = new IntersectionObserver((entries) => entries.some((e) => e.isIntersecting) && callback(), {
    rootMargin: '600px',
  });
  io.observe(node);
  return {
    update(next: () => void) {
      callback = next;
    },
    destroy() {
      io.disconnect();
    },
  };
}
