// V115-ST5 The Stats view's place: page, range (remembered for the session) and the back stack
// of channel, category and day pages. ST16 asks for a channel's page from a tab's menu.
// V115-ST23 Back walks Stats first: the page over a list, then the pages picked before; only an
// empty trail leaves Stats (the window's own history).

import type { RangeKey } from './format';
import { Trail } from './trail';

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
  /** Page, sub pages and the trail of places before; one object, so a step back is one write. */
  #at = $state.raw(new Trail<StatsPage, Sub>('overview'));
  range = $state<RangeKey>('days30');
  /** History's month ("yyyy-mm"), null for this month. */
  month = $state<string | null>(null);
  /** Bumped when something outside the view asks for it (a tab's menu): the window shows Stats. */
  asked = $state(0);
  /** Bumped on `stats:changed` and after a delete: the shown page reads again. */
  rev = $state(0);

  get page(): StatsPage {
    return this.#at.here.page;
  }

  /** Channel, category and day pages over the page, newest last. */
  get stack(): readonly Sub[] {
    return this.#at.here.stack;
  }

  get sub(): Sub | null {
    return this.stack[this.stack.length - 1] ?? null;
  }

  /** Back stays in Stats. */
  get canBack(): boolean {
    return this.#at.canBack;
  }

  go(page: StatsPage): void {
    this.#at = this.#at.go(page);
  }

  push(sub: Sub): void {
    this.#at = this.#at.push(sub);
  }

  /** One step back within Stats; false when there is none (Back then leaves Stats). */
  back(): boolean {
    const to = this.#at.back();
    if (!to) return false;
    this.#at = to;
    return true;
  }

  /** Escape: only off a sub page, never back across a page switch. */
  up(): boolean {
    const to = this.#at.up();
    if (!to) return false;
    this.#at = to;
    return true;
  }

  /** V115-ST16 "See stats" on a tab: the channel's page over Channels; Back then shows Channels. */
  openChannel(key: string, name: string): void {
    this.#at = Trail.at<StatsPage, Sub>({ page: 'channels', stack: [{ kind: 'channel', key, name }] });
    this.asked++;
  }

  /** V115-ST23 Stats is shown again: Back starts here, not at pages from an earlier visit. */
  entered(): void {
    this.#at = Trail.at<StatsPage, Sub>(this.#at.here);
  }

  /** V115-ST12 A milestone card. */
  openPage(page: string | null | undefined): void {
    const known = PAGES.find((p) => p.value === page);
    if (known) this.#at = Trail.at<StatsPage, Sub>({ page: known.value, stack: [] });
  }

  changed(): void {
    this.rev++;
  }
}

export const statsPlace = new StatsPlace();
