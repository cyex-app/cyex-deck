// Channel tabs (spec 02). Rust owns the list (the `tabs` settings partition) and every
// edit goes through `apply`. This adds what isn't stored: live status (1.29), which tabs
// are popped out (1.51, 3.14), unread chats (U9), whether a close can be undone (U10) and
// which tab plays out of sight (V102-15) and which tabs are muted (V106-25).

import { popOut } from '../../app/panels';
import type { ChannelInfo } from '../../ipc/bindings/ChannelInfo';
import type { FeedNews } from '../../ipc/bindings/FeedNews';
import type { RoomUnread } from '../../ipc/bindings/RoomUnread';
import { unreadAfter, type UnreadRooms } from './unreadRooms';
import type { Tab } from '../../ipc/bindings/Tab';
import type { TabGroup } from '../../ipc/bindings/TabGroup';
import type { TabOp } from '../../ipc/bindings/TabOp';
import type { Tile } from '../../ipc/bindings/Tile';
import type { TileShow } from '../../ipc/bindings/TileShow';
import { tabsIpc } from '../../ipc/tabs';
import { windowsIpc } from '../../ipc/windows';
import { accounts } from '../../lib/accounts.svelte';
import { settings } from '../../lib/settings.svelte';
import { styledText } from '../../lib/nameStyle.ts';
import { toast } from '../../lib/toast.svelte';
import { audioFocus } from './audioFocus.svelte';
import { hiddenTabs } from './barLayout';
import { bumped, cleared, feedsOf, mentionNews, readElsewhere, waiting, type FeedCounts } from './feedNews';
import { isMentionsFeed } from '../chat/mentionsTab';
import { readMentions } from '../chat/readMentions';
import { markColor } from './markColor';
import { muter } from './muter';
import { dockRaid } from './raidTabs';
import { popoutRefs } from './popoutClose';
import { sounding } from './sounding.svelte';
import { tabSoundMode, type TabSoundMode } from './tabSound';
import { errorText } from '../../lib/errors';
import { foldAfter } from '../chat/chatPlace';

export type LiveState = 'live' | 'rerun' | null;
export type UnreadState = 'message' | 'mention' | null;

const TAB_ROUTE = 'tab/';
const CHAT_ROUTE = 'chat/';

export const tabRoute = (id: string) => `${TAB_ROUTE}${id}`;
/** 1.58 A tile's chat on its own. */
export const chatRoute = (tileId: string) => `${CHAT_ROUTE}${tileId}`;

/** 3.11, V101-14 The chat's share of a tile by default, as `DEFAULT_RATIO` in
 * crates/settings/src/schema/tabs/mod.rs. */
export const DEFAULT_RATIO = 0.28;

class TabsStore {
  /** Last live check, by channel id. */
  live = $state.raw<Record<string, ChannelInfo>>({});
  /** Tabs shown in their own window. */
  popped = $state.raw<Set<string>>(new Set());
  /** V110-F18 The windows list has been read once (`popped` is real, not just empty). */
  ready = $state(false);
  /** 1.58 Tiles whose chat is in its own window. */
  chats = $state.raw<Set<string>>(new Set());
  /** U9 Chats with news, by `account/login`. */
  unread = $state.raw<UnreadRooms>({});
  /** U10 Something closed can come back. */
  reopenable = $state(false);
  /** V102-15 The tab whose stream keeps playing while another tab or view shows. */
  held = $state<string | null>(null);
  /** V106-25 Tabs muted from their right-click menu (not saved). */
  muted = $state.raw<Set<string>>(new Set());
  /** V107-H15 Lines in feeds (the Mentions tab) since their tab was last shown. */
  feedNews = $state.raw<FeedCounts>({});

  get list(): Tab[] {
    return settings.v.tabs?.tabs ?? [];
  }

  get groups(): TabGroup[] {
    return settings.v.tabs?.groups ?? [];
  }

  get active(): string | null {
    return settings.v.tabs?.active ?? null;
  }

  get lastShow(): TileShow {
    return settings.v.tabs?.lastShow ?? { player: true, chat: true };
  }

  tab(id: string | null | undefined): Tab | undefined {
    return id ? this.list.find((t) => t.id === id) : undefined;
  }

  group(id: string | null | undefined): TabGroup | undefined {
    return id ? this.groups.find((g) => g.id === id) : undefined;
  }

  /** F17 Tabs "Only live tabs" leaves out of the bar now: the one on screen, one playing
   * out of sight and popped-out ones stay. */
  hidden(current: string | null): Set<string> {
    return hiddenTabs(this.list, settings.v.appearance.tabOnlyLive, [current, this.held, ...this.popped], this.live);
  }

  /** Tab ids in the bar's order, without those folded into a collapsed group or left out by
   * "Only live tabs" (the one on screen stays). What Ctrl+Tab and the wheel step through
   * (V102-04). */
  shownIds(current: string | null): string[] {
    const hidden = this.hidden(current);
    return this.list
      .filter((t) => !hidden.has(t.id) && (!this.group(t.group)?.collapsed || t.id === current))
      .map((t) => t.id);
  }

  /** The tab holding a tile. */
  tabOf(tileId: string): Tab | undefined {
    return this.list.find((t) => tiles(t).some((x) => x.id === tileId));
  }

  liveState(tab: Tab): LiveState {
    let state: LiveState = null;
    for (const tile of tiles(tab)) {
      const stream = this.live[tile.channel.id]?.stream;
      if (stream && !stream.rerun) return 'live';
      if (stream) state = 'rerun';
    }
    return state;
  }

  /** U9 How lit the tab is, per Settings → Appearance. */
  unreadState(tab: Tab): UnreadState {
    const mode = settings.v.appearance.tabUnread;
    if (mode === 'off') return null;
    let state: UnreadState = null;
    if (mentionNews(this.feedNews, tab)) return 'mention';
    for (const tile of tiles(tab)) {
      if (!tile.show.chat) continue;
      const level = this.unread[roomKey(tile.account, tile.channel.login)]?.level;
      if (level === 'mention') return 'mention';
      if (level === 'message' && mode === 'all') state = 'message';
    }
    return state;
  }

  /** V108-N11 The latest highlight rule's colour among the tab's unseen chats, if any. */
  markColor(tab: Tab): string | null {
    if (settings.v.appearance.tabUnread === 'off') return null;
    return markColor(tiles(tab).map((tile) => (tile.show.chat ? this.unread[roomKey(tile.account, tile.channel.login)]?.color : null)));
  }

  /** V107-Mr Unseen mentions across the tab's shown chats; 0 when tabs don't light up. */
  mentionCount(tab: Tab): number {
    if (settings.v.appearance.tabUnread === 'off') return 0;
    // A room shown twice counts once.
    const rooms = new Set<string>();
    for (const tile of tiles(tab)) if (tile.show.chat) rooms.add(roomKey(tile.account, tile.channel.login));
    let n = mentionNews(this.feedNews, tab);
    for (const r of rooms) n += this.unread[r]?.mentions ?? 0;
    return n;
  }

  async load(): Promise<void> {
    // V119-17 Listening before asking: a chat seen between the two left its count on the tab.
    let asked = false;
    const early: RoomUnread[] = [];
    await tabsIpc.onUnread((u) => (asked ? this.setUnread(u, false) : void early.push(...u)));
    const [live, panels, unread, reopenable, muted] = await Promise.all([
      tabsIpc.live(),
      windowsIpc.panels(),
      tabsIpc.unread(),
      tabsIpc.reopenable(),
      tabsIpc.muted(),
    ]);
    this.setLive(live);
    this.setPopped(panels);
    this.ready = true;
    this.setUnread([...unread, ...early], true);
    asked = true;
    this.reopenable = reopenable;
    this.muted = new Set(muted);
    await tabsIpc.onLive((l) => this.setLive(l));
    await windowsIpc.onPanels((p) => this.setPopped(p));
    await tabsIpc.onFeedNews((f) => this.feedLine(f));
    // V118-95 Seen in Global mentions.
    readMentions.onRead((keys) => (this.feedNews = readElsewhere(this.feedNews, keys)));
    await tabsIpc.onReopenable((r) => (this.reopenable = r));
    await tabsIpc.onMuted((ids) => (this.muted = new Set(ids)));
  }

  /** V106-25 Mutes or unmutes everything in a tab. Shown at once, so a quick second action reads
   * the new state; undone if Rust refuses (s3-9 unless a newer toggle came after it). */
  mute = muter({
    get: () => this.muted,
    set: (ids) => (this.muted = ids),
    send: (id, on) => tabsIpc.mute(id, on),
    fail: (e) => toast.error(errorText(e)),
  });

  /** V106-25 The tab holding the tile is muted. V108-N13 Or another stream in the tab has the sound. */
  tileMuted(tileId: string): boolean {
    const tab = this.tabOf(tileId);
    return !!tab && (this.muted.has(tab.id) || this.focusHushed(tab, tileId));
  }

  /** V108-N13 The tab's stream tiles whose channel is on air now (a rerun plays too). */
  liveStreamIds(tab: Tab): string[] {
    return tiles(tab)
      .filter((t) => !t.feed && t.show.player && this.live[t.channel.id]?.stream)
      .map((t) => t.id);
  }

  /** V108-F42 Another stream of the tile's tab has the sound, so a press on it moves the sound here. */
  soundElsewhere(tileId: string): boolean {
    const tab = this.tabOf(tileId);
    return !!tab && this.focusHushed(tab, tileId);
  }

  /** V108-N13 Another stream in the tab has the sound (a tile's own mute and volume stay as set). */
  focusHushed(tab: Tab, tileId: string): boolean {
    return audioFocus.hushed(tab.id, tileId, streamIds(tab), this.liveStreamIds(tab));
  }

  /** V106-25 What the tab's sound badge shows. A popped-out tab plays in its own window, so
   * here it only ever shows muted. A held tab with every player muted shows crossed too (V102-15). */
  sound(tab: Tab): TabSoundMode {
    const players = tiles(tab).filter((t) => !t.feed && t.show.player);
    // V115-T3 `held` read last: a switch moves it, and only tabs with every player muted look at it.
    const heldMuted = players.length > 0 && players.every((t) => t.muted) && this.held === tab.id;
    const heard = tiles(tab).filter((t) => !this.focusHushed(tab, t.id));
    return tabSoundMode(sounding.wouldPlay(new Set(heard.map((t) => t.id))), this.muted.has(tab.id), heldMuted, this.liveStreamIds(tab).length > 0);
  }

  /** V106-25 The tab has a player on air, so it can be muted. */
  canPlay(tab: Tab): boolean {
    return this.liveStreamIds(tab).length > 0;
  }

  /** Applies an edit. Resolves with the id of a new tab or group. */
  async apply(op: TabOp): Promise<string | null> {
    // V107-A8 Only the newest tabs edit lands; a newer change seen meanwhile is read again.
    const n = settings.begin('tabs');
    try {
      const applied = await tabsIpc.apply(op);
      await settings.finish('tabs', n, applied.tabs);
      return applied.made;
    } catch (e) {
      await settings.finish('tabs', n, undefined, false);
      toast.error(errorText(e));
      return null;
    }
  }

  /** V101-20 Hide chat / Show chat, Hide stream / Show stream (the player's button, the tab menu).
   *  V113-35 Drawn at once, saved after: a folded chat is back on this frame, not after the round trip. */
  async show(tile: Tile, show: TileShow): Promise<void> {
    if (!show.player && !show.chat) return;
    const n = settings.begin('tabs');
    tile.chatFolded = foldAfter({ chat: tile.show.chat, folded: !!tile.chatFolded }, show);
    tile.show = { ...show };
    try {
      const applied = await tabsIpc.apply({ op: 'show', tile: tile.id, show });
      await settings.finish('tabs', n, applied.tabs);
    } catch (e) {
      // Read back, so the tile is as saved again.
      await settings.finish('tabs', n, undefined, true);
      toast.error(errorText(e));
    }
  }

  /** V119-25 The tab on its way to the screen until Rust has answered: a line that lands meanwhile is
   *  seen there, it must not count. */
  private opening: string | null | undefined;

  activate(id: string | null): void {
    const tab = this.tab(id);
    if (tab) {
      const seen = waiting(this.feedNews, tab);
      this.feedNews = cleared(this.feedNews, tab);
      readMentions.read(seen);
    }
    if (id === this.active) return;
    this.opening = id;
    void this.apply({ op: 'activate', tab: id }).finally(() => {
      if (this.opening === id) this.opening = undefined;
    });
  }

  /** V107-H15 Lines landed in a feed (counted unless its tab is on screen or in a window) or left it. */
  private feedLine(news: FeedNews): void {
    const front = this.opening === undefined ? this.active : this.opening;
    const shown = [this.tab(front), ...[...this.popped].map((id) => this.tab(id))].filter((t) => !!t);
    if (!isMentionsFeed(news.feed)) {
      this.feedNews = bumped(this.feedNews, news, shown);
      return;
    }
    this.feedNews = bumped(this.feedNews, { ...news, added: readMentions.fresh(news.added) }, shown);
    if (shown.some((t) => feedsOf(t).includes(news.feed))) readMentions.read(news.added);
  }

  close(ids: string[]): void {
    if (!ids.length) return;
    // V108-N13 A closed tab's sound pick goes with it (a reopened tab starts with its first stream).
    for (const id of ids) audioFocus.forget(id);
    void this.apply({ op: 'close', tabs: ids });
  }

  /** U10 Resolves with the tab it brought back, if any. */
  async reopen(): Promise<string | null> {
    const n = settings.begin('tabs');
    try {
      const applied = await tabsIpc.reopen();
      await settings.finish('tabs', n, applied.tabs);
      return applied.made;
    } catch (e) {
      await settings.finish('tabs', n, undefined, false);
      toast.error(errorText(e));
      return null;
    }
  }

  /** 1.51 Opens the tab in its own window; the main window shows where it went. */
  popOut(tab: Tab): void {
    void popOut(tabRoute(tab.id), label(tab));
  }

  /** 3.14 Closes the tab's own window; it's back in the main window. */
  dock(id: string): void {
    dockRaid(id); // V110-F18 a raid pop-out's tab stays; a plain one has no mark
    windowsIpc.closePanel(tabRoute(id)).catch((e) => toast.error(errorText(e)));
  }

  /** 3.14 The chat's window closes; it's back next to the stream. */
  dockChat(tileId: string): void {
    windowsIpc.closePanel(chatRoute(tileId)).catch((e) => toast.error(errorText(e)));
  }

  /** V110-A-idea Every tab and chat pop-out goes back to the main window. */
  dockAll(): void {
    for (const r of popoutRefs({ tabs: this.popped, chats: this.chats })) {
      if (r.kind === 'tab') this.dock(r.id);
      else this.dockChat(r.id);
    }
  }

  private setLive(list: ChannelInfo[]): void {
    this.live = Object.fromEntries(list.map((c) => [c.id, c]));
  }

  private setUnread(rooms: RoomUnread[], all: boolean): void {
    this.unread = unreadAfter(all ? {} : this.unread, rooms);
  }

  private setPopped(routes: string[]): void {
    const ids = (prefix: string) => new Set(routes.filter((r) => r.startsWith(prefix)).map((r) => r.slice(prefix.length)));
    this.popped = ids(TAB_ROUTE);
    this.chats = ids(CHAT_ROUTE);
  }
}

export const tabs = new TabsStore();

/** Rust reads a removed account's tiles anonymously. */
function roomKey(account: string | null, login: string): string {
  const known = account && accounts.list.some((a) => a.userId === account);
  return `${known ? account : ''}/${login}`;
}

/** V108-N13 The tab's tiles that play a stream, in tab order. */
export function streamIds(tab: Tab): string[] {
  return tiles(tab)
    .filter((t) => !t.feed && t.show.player)
    .map((t) => t.id);
}

export function tiles(tab: Tab): Tile[] {
  return tab.columns.flatMap((c) => c.tiles);
}

/** 1.22 The alias (always as the user typed it), or the usernames. V115-09 A tab always shows the
 *  username, whatever the Names setting says, in its own letter case (LiptonGod, not liptongod). */
export function label(tab: Tab): string {
  return tab.alias ?? tiles(tab).map((t) => t.feed ?? styledText({ login: t.channel.login, display: t.channel.name }, 'username')).join(', ');
}

/** What Sort tabs A-Z orders by: what the tab shows. */
export function sortLabel(tab: Tab): string {
  return label(tab);
}
