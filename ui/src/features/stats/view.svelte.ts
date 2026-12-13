// V115-ST5 The Stats view's place: page, range (remembered for the session) and the back stack
// of channel, category and day pages. ST16 asks for a channel's page from a tab's menu.

import type { RangeKey } from './format';

export type StatsPage = 'overview' | 'history' | 'channels' | 'categories' | 'streams' | 'chat' | 'milestones';

export const PAGES: readonly { value: StatsPage; label: string }[] = [
  { value: 'overview', label: 'Overview' },
  { value: 'history', label: 'History' },
  { value: 'channels', label: 'Channels' },
  { value: 'categories', label: 'Categories' },
  { value: 'streams', label: 'Streams' },
  { value: 'chat', label: 'Chat' },
  { value: 'milestones', label: 'Milestones' },
];

export type Sub =
  | { kind: 'channel'; key: string; name: string }
  | { kind: 'category'; name: string | null }
  | { kind: 'day'; day: string };

/** Pages that use the range picker. */
export const RANGED: ReadonlySet<StatsPage> = new Set(['overview', 'channels', 'categories', 'chat']);

class StatsPlace {
  page = $state<StatsPage>('overview');
  range = $state<RangeKey>('days30');
  /** Channel, category and day pages over the page, newest last. */
  stack = $state<Sub[]>([]);
  /** History's month ("yyyy-mm"), null for this month. */
  month = $state<string | null>(null);
  /** Bumped when something outside the view asks for it (a tab's menu): the window shows Stats. */
  asked = $state(0);
  /** Bumped on `stats:changed` and after a delete: the shown page reads again. */
  rev = $state(0);

  get sub(): Sub | null {
    return this.stack[this.stack.length - 1] ?? null;
  }

  go(page: StatsPage): void {
    this.page = page;
    this.stack = [];
  }

  push(sub: Sub): void {
    this.stack = [...this.stack, sub];
  }

  back(): boolean {
    if (!this.stack.length) return false;
    this.stack = this.stack.slice(0, -1);
    return true;
  }

  /** V115-ST16 "See stats" on a tab: the channel's page over Channels. */
  openChannel(key: string, name: string): void {
    this.page = 'channels';
    this.stack = [{ kind: 'channel', key, name }];
    this.asked++;
  }

  /** V115-ST12 A milestone card. */
  openPage(page: string | null | undefined): void {
    const known = PAGES.find((p) => p.value === page);
    if (known) this.go(known.value);
  }

  changed(): void {
    this.rev++;
  }
}

export const statsPlace = new StatsPlace();
