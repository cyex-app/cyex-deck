// V113-15 Stream Together: the Shared Chat sessions of the channels on screen, the offer to add
// the partners' streams to the tab, what was added and the notes a session change leaves.
// Rules in together.ts. Kept per window, in memory: sessions are short.

import type { ChannelCard } from '../../ipc/bindings/ChannelCard';
import type { SharedChatUpdate } from '../../ipc/bindings/SharedChatUpdate';
import type { Tab } from '../../ipc/bindings/Tab';
import type { Tile } from '../../ipc/bindings/Tile';
import { homeIpc } from '../../ipc/browse';
import { chatxIpc } from '../../ipc/chatx';
import { tabs, tiles } from './tabs.svelte';
import { closeable, hostTile, offerable, offerKey, type Partner, remember, room, type SessionNow, sessionNotes } from './together.ts';

/** Streams added in a session: where to, for whom, which channels. */
interface Added {
  tab: string;
  host: string;
  channels: string[];
}

export interface Offer {
  tab: Tab;
  host: Tile;
  session: string | null;
  /** Partners not in the tab yet. */
  offer: Partner[];
  key: string;
}

class Together {
  /** By channel login. */
  sessions = $state.raw<Record<string, SessionNow>>({});
  /** Channel ids left unticked, by session. */
  unticked = $state.raw<Record<string, string[]>>({});
  /** The offer key a tab's bar was closed for. */
  dismissed = $state.raw<Record<string, string>>({});
  /** By session id. */
  added = $state.raw<Record<string, Added>>({});
  /** A note on an added tile (left, ended), by tile id. */
  notes = $state.raw<Record<string, string>>({});
  /** "Close their streams", once per ended session, by tab id. */
  closing = $state.raw<Record<string, { host: string; tiles: string[] }>>({});
  /** The picker: for this tab and host tile. */
  picker = $state<{ tab: string; tile: string } | null>(null);
  /** Partner channels as Twitch reads them now (avatar, live), by id. */
  cards = $state.raw<Record<string, ChannelCard | null>>({});

  private listening = false;
  private asked = new Set<string>();

  /** Follows a chat's channel: its session now, and every change. */
  watch(login: string): void {
    if (!this.listening) {
      this.listening = true;
      void chatxIpc.onShared((e) => this.update(e));
    }
    if (this.asked.has(login)) return;
    this.asked.add(login);
    chatxIpc
      .sharedState(login)
      .then((s) => !this.sessions[s.channel] && s.session && this.update(s))
      .catch(() => {});
  }

  /** The tab's offer, if a tile of it carries one (whether the bar shows is up to `barFor`). */
  offerIn(tab: Tab | undefined): Offer | null {
    if (!tab) return null;
    const list = tiles(tab);
    const host = hostTile(list, (id) => !!tabs.live[id]?.stream, (login) => (this.sessions[login]?.participants.length ?? 0) > 1) as Tile | null;
    if (!host) return null;
    const now = this.sessions[host.channel.login];
    const offer = offerable(now.participants, host.channel.id, list);
    if (!offer.length || !room(list)) return null;
    return { tab, host, session: now.session, offer, key: offerKey(now.session, now.participants) };
  }

  dismiss(tab: string, key: string): void {
    this.dismissed = { ...this.dismissed, [tab]: key };
  }

  uncheckedIn(session: string | null): string[] {
    return (session && this.unticked[session]) || [];
  }

  open(o: Offer): void {
    this.picker = { tab: o.tab.id, tile: o.host.id };
    void this.loadCards(o.offer.map((p) => p.id));
  }

  /** Live and avatar for the picker; `null` per channel when Twitch didn't say. */
  private async loadCards(ids: string[]): Promise<void> {
    const want = ids.filter((id) => !(id in this.cards));
    if (!want.length) return;
    let got: ChannelCard[] = [];
    try {
      got = await homeIpc.channels(want);
    } catch {
      /* unknown: shown as live */
    }
    const next = { ...this.cards };
    for (const id of want) next[id] = got.find((c) => c.id === id) ?? null;
    this.cards = next;
  }

  /** Live: `true`/`false`, `null` when not known. */
  live(id: string): boolean | null {
    const c = this.cards[id];
    return c ? !!c.stream : null;
  }

  /** Adds the ticked partners to the tab, video only, and remembers the rest for the session. */
  async add(o: Offer, ticked: ReadonlySet<string>): Promise<void> {
    const picked = o.offer.filter((p) => ticked.has(p.id));
    if (o.session) this.unticked = remember(this.unticked, o.session, o.offer.map((p) => p.id), ticked);
    this.dismiss(o.tab.id, o.key);
    if (!picked.length) return;
    await tabs.apply({
      op: 'addInto',
      tab: o.tab.id,
      channels: picked.map((p) => ({ id: p.id, login: p.login, name: p.name })),
      show: { player: true, chat: false },
      account: o.host.account,
    });
    if (!o.session) return;
    const before = this.added[o.session];
    const channels = [...new Set([...(before?.channels ?? []), ...picked.map((p) => p.id)])];
    this.added = { ...this.added, [o.session]: { tab: o.tab.id, host: o.host.channel.login, channels } };
  }

  /** Closes the streams added in an ended session. */
  closeTheirs(tab: string): void {
    const c = this.closing[tab];
    this.forgetClosing(tab);
    const open = tabs.tab(tab);
    const still = new Set(open ? tiles(open).map((t) => t.id) : []);
    for (const tile of c?.tiles.filter((t) => still.has(t)) ?? []) void tabs.apply({ op: 'closeTile', tile });
  }

  forgetClosing(tab: string): void {
    this.closing = without(this.closing, tab);
  }

  forgetNote(tile: string): void {
    this.notes = without(this.notes, tile);
  }

  private update(e: SharedChatUpdate): void {
    const login = e.channel.toLowerCase();
    const next: SessionNow = { session: e.session, participants: e.participants };
    this.sessions = { ...this.sessions, [login]: next };
    for (const [session, a] of Object.entries(this.added)) {
      if (a.host !== login) continue;
      const tab = tabs.tab(a.tab);
      const list = tab ? tiles(tab) : [];
      const notes = { ...this.notes };
      for (const [channel, note] of Object.entries(sessionNotes(a.channels, session, next))) {
        for (const t of list.filter((x) => !x.feed && x.channel.id === channel)) {
          if (note) notes[t.id] = note;
          else delete notes[t.id];
        }
      }
      this.notes = notes;
      if (next.session === session) continue;
      // Over: offer closing once, then forget the session's adds.
      const left = closeable(a.channels, list);
      if (left.length) this.closing = { ...this.closing, [a.tab]: { host: login, tiles: left } };
      this.added = without(this.added, session);
    }
  }
}

export const together = new Together();

function without<T>(o: Readonly<Record<string, T>>, key: string): Record<string, T> {
  const out = { ...o };
  delete out[key];
  return out;
}
