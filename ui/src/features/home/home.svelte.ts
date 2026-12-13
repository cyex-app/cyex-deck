// Home's data (1.6, H2): the picked account's follows and the starred channels, refreshed
// every minute while home shows. The switcher reads the follows too.

import type { ChannelCard } from '../../ipc/bindings/ChannelCard';
import type { NextStream } from '../../ipc/bindings/NextStream';
import { homeIpc, scheduleIpc } from '../../ipc/browse';
import { accounts } from '../../lib/accounts.svelte';
import { everyShown } from '../../lib/awake';
import { errorText } from '../../lib/errors';
import { latest } from '../../lib/latest';
import { reuseList, reuseMap } from '../../lib/reuse';
import { settings } from '../../lib/settings.svelte';
import { toast } from '../../lib/toast.svelte';
import { applyUpdate } from './followsUpdate';

const POLL_MS = 60_000;
const byId = (c: ChannelCard) => c.id;

class HomeStore {
  /** Account picked in home's header; `null` follows the default. */
  picked = $state<string | null>(null);
  follows = $state.raw<ChannelCard[] | null>(null);
  favorites = $state.raw<ChannelCard[]>([]);
  /** V108-N03 The next planned stream of offline follows and favorites, by channel id. */
  next = $state.raw<ReadonlyMap<string, NextStream>>(new Map());
  error = $state<string | null>(null);
  loading = $state(false);
  /** Whose follows `follows` holds. */
  private owner: string | null = null;
  /** V115-L2 The app's version of the list `follows` holds. */
  private version: number | null = null;

  /** Accounts that can list follows (1.54). */
  get able(): string[] {
    return accounts.list.filter((a) => a.features.includes('followedList')).map((a) => a.userId);
  }

  /** The account whose follows show: the picked one, else the default, else any able one. */
  get account(): string | null {
    const able = this.able;
    if (this.picked && able.includes(this.picked)) return this.picked;
    const def = accounts.current?.userId;
    return def && able.includes(def) ? def : (able[0] ?? null);
  }

  private refreshes = latest();
  private favSeq = latest();
  private nextSeq = latest();

  async refresh(force = false): Promise<void> {
    const account = this.account;
    const ids = settings.v.browse.favorites.map((c) => c.id);
    // A newer refresh or a favorites reload makes this one's answer stale.
    const live = this.refreshes.begin();
    const favLive = this.favSeq.begin();
    this.loading = true;
    // V115-L2 The list this page holds and its version: the app sends only what changed since.
    const base = this.owner === account ? this.follows : null;
    const have = base ? this.version : null;
    const [follows, favorites] = await Promise.allSettled([
      account ? this.loadFollows(account, force, base, have) : Promise.resolve(null),
      homeIpc.channels(ids),
    ]);
    if (!live()) return;
    this.loading = false;
    // V115-H3 Unchanged channels keep their objects, an unchanged list stays the same list.
    if (favorites.status === 'fulfilled' && favLive()) this.favorites = reuseList(this.favorites, favorites.value, byId);
    // V108-N03 Not awaited: the cards show first, the "next" lines follow.
    void this.loadNext(follows.status === 'fulfilled' ? (follows.value?.list ?? []) : (this.follows ?? []));
    if (this.account !== account) return;
    if (follows.status === 'fulfilled') {
      this.follows = follows.value?.list ?? null;
      this.version = follows.value?.version ?? null;
      this.owner = account;
      this.error = null;
    } else {
      if (this.owner !== account) this.follows = null;
      // V108-F11 The grid stays as it was; a refresh asked for by hand says it failed.
      else if (force) toast.error("Couldn't refresh.", { key: 'home.refresh' });
      // v1.07 A sentence, not the raw Rust error (or [object Object]).
      this.error = errorText(follows.reason, 'load who you follow');
    }
  }

  /** V115-L2 The account's follows as `base` (version `have`) plus what changed since. A change
   *  that doesn't fit `base` asks once more for the whole list as the app keeps it. */
  private async loadFollows(
    account: string,
    force: boolean,
    base: ChannelCard[] | null,
    have: number | null,
  ): Promise<{ list: ChannelCard[]; version: number }> {
    const got = await homeIpc.followsUpdate(account, force, have);
    const list = applyUpdate(base, got);
    if (list) return { list, version: got.version };
    const whole = await homeIpc.followsUpdate(account, false, null);
    return { list: applyUpdate(base, whole) ?? [], version: whole.version };
  }

  /** V108-N03 One batched read for the offline channels on screen. The app keeps answers
   *  15 minutes, so the minute poll costs nothing until they are old. Failures show nothing. */
  private async loadNext(follows: ChannelCard[]): Promise<void> {
    const ids = [...new Set([...follows, ...this.favorites].filter((c) => !c.stream).map((c) => c.id))];
    if (!ids.length) {
      if (this.next.size) this.next = new Map();
      return;
    }
    const live = this.nextSeq.begin();
    try {
      const got = await scheduleIpc.next(ids);
      if (live()) this.next = reuseMap(this.next, new Map(got.map((n) => [n.id, n])));
    } catch {
      // The lines stay as they were.
    }
  }

  /** Loads once if nothing is loaded yet, e.g. for the switcher. */
  ensure(): void {
    if (!this.loading && this.owner !== this.account) void this.refresh();
  }

  /** Refreshes now and every minute until the returned stop is called. V107-H1 Not
   *  while the window is hidden: once when it shows. */
  watch(): () => void {
    void this.refresh();
    return everyShown(() => void this.refresh(), POLL_MS);
  }

  /** Favorites changed: fetch just those. */
  async reloadFavorites(): Promise<void> {
    const ids = settings.v.browse.favorites.map((c) => c.id);
    const live = this.favSeq.begin();
    try {
      const f = await homeIpc.channels(ids);
      if (live()) this.favorites = reuseList(this.favorites, f, byId);
    } catch {
      // Kept as they were; the next refresh tries again.
    }
  }
}

export const home = new HomeStore();
