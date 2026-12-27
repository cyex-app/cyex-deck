// Opening channels from home and discover (1.6): their tab if one shows only them, else a
// new tab. H3 picks several and opens them side by side. H2 favorites live in settings.

import type { Tab } from '../../ipc/bindings/Tab';
import type { TabChannel } from '../../ipc/bindings/TabChannel';
import type { TileShow } from '../../ipc/bindings/TileShow';
import { settings } from '../../lib/settings.svelte';
import { toast } from '../../lib/toast.svelte';
import { addChannels, arrange } from '../tabs/arrange';
import { defaultLayout, keptLayout, type MultiLayout, newcomers, offered } from '../tabs/multiLayout';
import { label, streamIds, tabs, tiles } from '../tabs/tabs.svelte';
import { fits, MAX_PICKED, roomText, toggled } from './picks';

/** 1.6 The three quick options. */
export type Layout = 'stream' | 'both' | 'chat';

export const LAYOUTS: Record<Layout, TileShow> = {
  stream: { player: true, chat: false },
  both: { player: true, chat: true },
  chat: { player: false, chat: true },
};

export const LAYOUT_LABELS: Record<Layout, string> = {
  stream: 'Stream',
  both: 'Stream and chat',
  chat: 'Chat',
};

export interface Channel {
  id: string;
  login: string;
  name: string;
}

export interface OpenHow {
  layout?: Layout;
  /** Middle click: open the tab without leaving this view. */
  background?: boolean;
}

/** What home and discover need from the main window. */
export interface Nav {
  /** Shows a tab. */
  show: (tabId: string) => void;
  /** The account new tabs use. */
  account: () => string | null;
}

const plain = (c: Channel): TabChannel => ({ id: c.id, login: c.login, name: c.name });

/** Channels whose tab is on its way: a second click before Rust answers would add another. */
const opening = new Set<string>();

export async function openChannel(nav: Nav, c: Channel, how: OpenHow = {}): Promise<void> {
  if (opening.has(c.id)) return;
  opening.add(c.id);
  try {
    await openOnce(nav, c, how);
  } finally {
    opening.delete(c.id);
  }
}

async function openOnce(nav: Nav, c: Channel, how: OpenHow): Promise<void> {
  const own = tabs.list.find((t) => {
    const list = tiles(t);
    return list.length === 1 && list[0].channel.id === c.id;
  });
  const show = how.layout ? LAYOUTS[how.layout] : null;
  if (own) {
    const tile = tiles(own)[0];
    if (show && (tile.show.player !== show.player || tile.show.chat !== show.chat)) {
      await tabs.apply({ op: 'edit', tile: tile.id, channel: tile.channel, show, account: tile.account });
    }
    if (how.background) toast.info(`${c.name} is already open.`);
    else nav.show(own.id);
    return;
  }
  // V108-C39b Adding makes the new tab active; a background open goes back to what was on screen.
  const before = tabs.active;
  const id = await tabs.apply({
    op: 'add',
    channel: plain(c),
    show: show ?? tabs.lastShow,
    account: nav.account(),
    alias: null,
    into: null,
  });
  if (!id) return;
  if (how.background) {
    tabs.activate(before);
    toast.success(`Opened ${c.name} in a new tab.`);
  } else nav.show(id);
}

/** V118-83 What a picked card, tile and row say. */
export const PICKED_WORD = 'In multi-view';

/** H3 Channels picked with Ctrl+click, across home and discover. */
class Picked {
  list = $state<Channel[]>([]);
  /** V118-100 Selecting: a plain click on a channel picks it, until they're opened or it's left. */
  selecting = $state(false);
  /** V118-83 The open tab they go into; `null`: a new one. */
  private into = $state<string | null>(null);
  /** V118-84 The layout picked in the bar. */
  private choice = $state<MultiLayout | null>(null);

  /** V118-100 The header shows the choices for them instead of sorting. */
  get active(): boolean {
    return this.selecting || this.list.length > 0;
  }

  /** The open tab they go into, while it's there. */
  get target(): Tab | null {
    return tabs.tab(this.into) ?? null;
  }

  /** How many channels the tab will show. */
  get count(): number {
    const t = this.target;
    return t ? tiles(t).length + newcomers(this.list, tiles(t)).length : this.list.length;
  }

  /** The layout they open in: the one picked here, else the open tab's own, else the usual one. */
  get layout(): MultiLayout | null {
    const n = this.count;
    if (n < 2) return null;
    if (this.choice && offered(n).includes(this.choice)) return this.choice;
    return (this.target && keptLayout(this.target.columns, this.target.tree)) ?? defaultLayout(n);
  }

  setTarget(tab: string | null): void {
    this.into = tab;
  }

  setLayout(l: MultiLayout): void {
    this.choice = l;
  }

  /** Open tabs with a stream, and whether the picked channels still fit. */
  targets(): { tab: Tab; fits: boolean; room: string }[] {
    return tabs.list
      .filter((t) => streamIds(t).length)
      .map((tab) => {
        const there = tiles(tab);
        return { tab, fits: fits(there.length, newcomers(this.list, there).length), room: roomText(there.length) };
      });
  }

  has(id: string): boolean {
    return this.list.some((c) => c.id === id);
  }

  toggle(c: Channel): void {
    const next = toggled(this.list, plain(c));
    if (!next) toast.info(`Multi-view takes ${MAX_PICKED} channels at most.`);
    else if (next.length) this.list = next;
    else this.clear();
  }

  clear(): void {
    this.list = [];
    this.into = null;
    this.choice = null;
  }

  /** V118-100 The Select button; leaving drops what was picked. */
  setSelecting(on: boolean): void {
    this.selecting = on;
    if (!on) this.clear();
  }

  private opening = false;

  async open(nav: Nav, layout: Layout): Promise<void> {
    const channels = this.list.map(plain);
    if (!channels.length || this.opening) return;
    const into = this.target;
    const there = into ? tiles(into) : [];
    const fresh = newcomers(channels, there);
    if (into && !fits(there.length, fresh.length)) return void toast.info(`${label(into)}: ${roomText(there.length)}`);
    this.opening = true;
    let id: string | null;
    try {
      const picked = this.choice && this.layout === this.choice ? this.choice : null;
      if (into) {
        // All of them there already: only the layout.
        if (!fresh.length && picked) await arrange(into, picked);
        id = !fresh.length || (await addChannels(into, fresh, LAYOUTS[layout], nav.account(), picked)) ? into.id : null;
      } else {
        id = await tabs.apply({ op: 'addMany', channels, show: LAYOUTS[layout], account: nav.account() });
        const made = tabs.tab(id);
        if (made && picked && picked !== defaultLayout(channels.length)) await arrange(made, picked);
      }
    } finally {
      this.opening = false;
    }
    if (!id) return;
    this.setSelecting(false);
    nav.show(id);
  }
}

export const picked = new Picked();

/** H2 */
export function isFavorite(id: string): boolean {
  return settings.v.browse.favorites.some((c) => c.id === id);
}

export function toggleFavorite(c: Channel): void {
  const list = settings.v.browse.favorites;
  const favorites = isFavorite(c.id) ? list.filter((x) => x.id !== c.id) : [...list, plain(c)];
  void settings.patch('browse', { favorites });
}
