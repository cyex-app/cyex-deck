<!-- Main window: title bar with the fixed views and the channel tabs (02), the tab bar on
     the side set in Settings (U5), then the view or tab on screen. Below 900 px wide, top
     tabs get a full-width row under the title bar (F03). A tab left while its
     stream plays keeps playing out of sight (V102-15). A view popped out of here comes back
     where it was when its window closes (V102-16). -->
<script lang="ts">
  import { listen } from '@tauri-apps/api/event';
  import { setContext, untrack } from 'svelte';

  import Button from '../components/Button.svelte';
  import EmptyState from '../components/EmptyState.svelte';
  import IconButton from '../components/IconButton.svelte';
  import MenuHost from '../components/MenuHost.svelte';
  import NoticeCards from '../components/NoticeCards.svelte';
  import Toasts from '../components/Toasts.svelte';
  import UnlockDialog from '../features/unlock/UnlockDialog.svelte';
  import TooltipHost from '../components/TooltipHost.svelte';
  import WindowChrome from '../components/WindowChrome.svelte';
  import WindowControls from '../components/WindowControls.svelte';
  import AccountMenu from '../features/accounts/AccountMenu.svelte';
  import BellButton from '../features/bell/BellButton.svelte';
  import { follow } from '../features/bell/follow';
  import ConnectionCounter from '../features/accounts/ConnectionCounter.svelte';
  import DiscoverView from '../features/discover/DiscoverView.svelte';
  import { discover } from '../features/discover/discover.svelte';
  import HomeView from '../features/home/HomeView.svelte';
  import { miner } from '../features/miner/miner.svelte';
  import ModViewPanel from '../features/modview/ModViewPanel.svelte';
  import { modviewPlace, modviewRoute } from '../features/modview/where.svelte';
  import StreamManagerView from '../features/streammanager/StreamManagerView.svelte';
  import { whispers } from '../features/whispers/whispers.svelte';
  import { globalTab } from '../features/chat/globalTab.svelte';
  import { isMentionsFeed, MENTIONS_FEED } from '../features/chat/mentionsTab';
  import { mentionsTab } from '../features/chat/mentionsTab.svelte';
  import { roomRoute } from '../features/chat/roomRoute';
  import { openAdd } from '../features/tabs/dialog.svelte';
  import LayoutButton from '../features/tabs/LayoutButton.svelte';
  import PoppedOut from '../features/tabs/PoppedOut.svelte';
  import Switcher from '../features/tabs/Switcher.svelte';
  import TabBar from '../features/tabs/TabBar.svelte';
  import ResumeDialog from '../features/tabs/ResumeDialog.svelte';
  import PageSignIn from '../features/subs/PageSignIn.svelte';
  import ShopDialog from '../features/subs/ShopDialog.svelte';
  import { shopState } from '../features/subs/shopState.svelte';
  import { resumeDialog } from '../features/tabs/resume.svelte';
  import TabOverlays from '../features/tabs/TabOverlays.svelte';
  import TabView from '../features/tabs/TabView.svelte';
  import UpdateBadge from '../features/update/UpdateBadge.svelte';
  import { openTarget, playerHotkeys, tileState } from '../features/player/players.svelte';
  import { type OpenHow, openChannel } from '../features/browse/open.svelte';
  import { tabHolding } from '../components/noticeActions';
  import AboveBar from '../features/tabs/AboveBar.svelte';
  import { BAR_SLOT, BarSlots } from '../features/tabs/aboveChat.svelte';
  import { barPlace, sideBarWidth } from '../features/tabs/barLayout';
  import SideGrip from '../features/tabs/SideGrip.svelte';
  import { sideWidth } from '../features/tabs/sideWidth';
  import { moveSlot, stepTab } from '../features/tabs/cycle';
  import { heldAfterStart, HoldKeeper, PlayingTabs, playingNow, PLAYERS } from '../features/tabs/hold';
  import { afterSwitch, canSleep, keptTabs } from '../features/tabs/keptTabs';
  import { audioFocus } from '../features/tabs/audioFocus.svelte';
  import { heardTile } from '../features/tabs/audioFocus';
  import { streamIds, tabs, tiles } from '../features/tabs/tabs.svelte';
  import { theatre } from '../features/tabs/theatre.svelte';
  import { stillHere, theatreTarget } from '../features/tabs/theatre';
  import { TheatreBar } from '../features/tabs/theatreBar.svelte';
  import { TheatreTaskbar } from '../features/tabs/theatreTaskbar.svelte';
  import { windowFullscreen } from '../features/tabs/windowFullscreen';
  import type { Tab } from '../ipc/bindings/Tab';
  import type { LinkTarget } from '../ipc/bindings/LinkTarget';
  import { accountsIpc } from '../ipc/accounts';
  import { notifyEvents } from '../ipc/notify';
  import { soundIpc } from '../ipc/sound';
  import { pluginsIpc } from '../ipc/plugins';
  import { tabsIpc } from '../ipc/tabs';
  import { windowsIpc } from '../ipc/windows';
  import { accounts } from '../lib/accounts.svelte';
  import { errorText } from '../lib/errors';
  import { gate } from '../lib/gate.svelte';
  import { keyHold, useHotkeys } from '../lib/hotkeys.svelte';
  import { emit } from '@tauri-apps/api/event';
  import { chatReloads, PressGate, playerReloads, RELOAD_ALL_EVENT, reloadPicks, takeAppReloaded } from '../features/tabs/reload';
  import { followFullscreen } from '../lib/layers';
  import { settings } from '../lib/settings.svelte';
  import { streamer } from '../lib/streamer.svelte';
  import { decodeSound } from '../lib/sound';
  import { lazy } from '../lib/lazy';
  import { toast } from '../lib/toast.svelte';
  import { watchTwitchBusy } from '../lib/twitchBusy';
  import { currentWindow } from '../lib/window.svelte';
  import { chatJump } from '../features/chat/chatJump.svelte';
  import DuplicatesDialog from '../features/settings/highlights/DuplicatesDialog.svelte';
  import { focusTabChat, inOtherField } from '../features/tabs/focusChat';
  import { popOut } from './panels';
  import { useRaidPop } from '../features/tabs/raidPop.svelte';
  import StreamerBar from './StreamerBar.svelte';
  import { useRootEffects } from './root.svelte';
  import { useDiscordActivity } from '../features/discord/discordActivity.svelte';
  import { useNavHistory } from '../lib/navHistory.svelte';
  import { statsPlace } from '../features/stats/view.svelte';
  import { statsLookups } from './statsLookups';

  // Views opened now and then load after the window is up (see the warm-up below).
  const minerView = lazy(() => import('../features/miner/MinerView.svelte'));
  const statsView = lazy(() => import('../features/stats/StatsView.svelte')); // V115-ST5
  const subsView = lazy(() => import('../features/subs/SubsView.svelte'));
  const cosmeticsView = lazy(() => import('../features/cosmetics/CosmeticsView.svelte'));
  const cyexView = lazy(() => import('../features/accounts/CyexView.svelte'));
  const dashboardView = lazy(() => import('../features/dashboard/CreatorDashboard.svelte'));
  const sheetFrame = lazy(() => import('../components/Sheet.svelte'));
  const viewSheet = lazy(() => import('./ViewSheet.svelte'));
  const settingsSheet = lazy(() => import('../features/settings/SettingsSheet.svelte'));

  type Fixed = 'home' | 'discover' | 'miner' | 'stats' | 'streamManager' | 'subs' | 'modview';
  /** V109-B15 Pages that float over the window like Settings. */
  /** V111-11 Whispers and Global mentions float over the window like Settings. */
  type Over = 'whispers' | 'mentions';
  type SheetPage = 'cosmetics' | 'cyex' | 'dashboard';
  /** Somewhere the main window can show. */
  type Place = { tab: string } | { view: Fixed };

  /** A fixed view, or `null` while a tab shows. */
  let fixed = $state<Fixed | null>(tabs.active ? null : 'home');
  /** The tab picked here, shown before Rust confirms it as the active one. */
  let picked = $state<string | null>(tabs.active);
  let settingsSection = $state('general');
  /** V108-S1 Settings show as a sheet over the tab or view, not in its place. */
  let settingsOpen = $state(false);
  let sheetPage = $state<SheetPage | null>(null);
  let over = $state<Over | null>(null);
  const SHEET_LABELS: Record<SheetPage, string> = { cosmetics: '7TV paint and badge', cyex: 'cyex cosmetics', dashboard: 'Creator dashboard' };
  let switcher = $state(false);

  const side = $derived(settings.v.appearance.tabBarSide);
  let width = $state(innerWidth);
  let height = $state(innerHeight); // V110-F42
  const current = $derived(fixed ? null : tabs.tab(picked) ? picked : tabs.active);
  const tab = $derived(tabs.tab(current));
  /** The tab drawn here now, not in its own window. */
  const shownTab = $derived(tab && !tabs.popped.has(tab.id) ? tab.id : null);
  /** F03 Where the tab bar goes now. V110-U54 "Above chat" is `AboveBar`'s. */
  const place = $derived(barPlace(side, width));
  // V110-U54 The tab views keep a slot for the one "Above chat" bar at the top of their chat.
  const barSlots = new BarSlots();
  setContext(BAR_SLOT, barSlots);
  let chromeSlot = $state<HTMLElement>();
  let rowSlot = $state<HTMLElement>();
  let barPark = $state<HTMLElement>();
  /** V108-N14 A stream of the tab on screen fills the window: no tab bars, no side chrome. */
  const theatreOn = $derived(!!shownTab && !!tab && stillHere(theatre.tile, tiles(tab).map((t) => t.id)) !== null);
  $effect(() => {
    if (theatre.tile && !theatreOn) untrack(() => theatre.leave());
  });
  // V110-B7 Theatre is fullscreen; the window controls show on hover at the top of the screen.
  const theatreBar = new TheatreBar();
  // V110-B10 The taskbar shows at the bottom edge; a window that stops being fullscreen leaves theatre.
  const theatreTaskbar = new TheatreTaskbar();
  // V110-N5 R2-1 After a reload that caught the window fullscreen (theatre or a player held it), nobody here wants it: give it back.
  if (currentWindow.isMain) void windowFullscreen.releaseStray();
  $effect(() => {
    windowFullscreen.theatre(theatreOn);
    if (!theatreOn) return;
    const stopBar = theatreBar.start();
    const stopTaskbar = theatreTaskbar.start();
    const stopWatch = windowFullscreen.watch(() => theatre.leave());
    return () => {
      stopBar();
      stopTaskbar();
      stopWatch();
    };
  });

  // V102-15 Which tab plays out of sight, worked out before the old tab leaves the page. It
  // stops once the tab on screen plays a live stream (below), or at once for a tab picked
  // while it's in its own window and live: its stream plays there.
  const keeper = new HoldKeeper();
  const seen = new PlayingTabs();
  /** Works out what keeps playing for a switch to `to`; `now` is the tab that then shows. */
  function switching(to: string | null, now: string | null) {
    const held = tabs.held && tabs.tab(tabs.held) && !tabs.popped.has(tabs.held) ? tabs.held : null;
    tabs.held = keeper.switch({ held, to, playing, playsElsewhere }, now);
  }
  $effect.pre(() => {
    const to = current;
    const now = shownTab;
    untrack(() => switching(to, now));
  });

  // V102-15 The tab on screen got its live stream playing: the one kept out of sight stops.
  // Media events don't bubble, so this listens on the way down.
  $effect(() => {
    const started = (e: Event) => {
      const v = e.target;
      if (!(v instanceof HTMLVideoElement) || !v.matches(PLAYERS)) return;
      const tab = v.closest('[data-tab-view]')?.getAttribute('data-tab-view') ?? null;
      const live = v.hasAttribute('data-live-stream');
      if (tab) seen.mark(tab, true);
      tabs.held = heldAfterStart({ held: tabs.held, shown: shownTab, tab, live });
    };
    // V111-27 A video stopping on its own updates what is remembered about its tab.
    const stopped = (e: Event) => {
      const v = e.target;
      if (!(v instanceof HTMLVideoElement) || !v.matches(PLAYERS)) return;
      const view = v.closest('[data-tab-view]');
      const tab = view?.getAttribute('data-tab-view');
      if (view && tab) seen.mark(tab, playingNow(view.querySelectorAll<HTMLVideoElement>(PLAYERS)));
    };
    const STOPS = ['pause', 'ended', 'emptied', 'abort'] as const;
    document.addEventListener('playing', started, true);
    for (const n of STOPS) document.addEventListener(n, stopped, true);
    return () => {
      document.removeEventListener('playing', started, true);
      for (const n of STOPS) document.removeEventListener(n, stopped, true);
    };
  });

  // Closed or popped out: nothing left to keep playing here.
  $effect(() => {
    const h = tabs.held;
    if (h && (!tabs.tab(h) || tabs.popped.has(h))) tabs.held = null;
  });

  // V114-M52 The last tabs shown stay in the page asleep (keptTabs.ts), so switching back builds nothing.
  let recent = $state<string[]>([]);
  const offBar = $derived(tabs.hidden(current));
  /** Tabs whose view failed to draw: not kept, so the next switch to one draws it afresh. */
  let broke = $state<ReadonlySet<string>>(new Set());
  /** Open, here, in the bar, and nothing in it that can't sleep. V108-N21 Nothing before the pick after a crash. */
  function mayStay(id: string): boolean {
    const t = tabs.tab(id);
    if (!t || resumeDialog.open || tabs.popped.has(id) || offBar.has(id) || broke.has(id)) return false;
    return canSleep(tiles(t), replaying);
  }
  const replaying = (tile: string) => {
    const s = tileState(tile);
    return s.replay && !!s.vod;
  };
  const kept = $derived(keptTabs({ recent, shown: shownTab, held: tabs.held, ok: mayStay }));
  let left: string | null = null;
  $effect.pre(() => {
    const now = shownTab;
    untrack(() => {
      // Not kept, so drawn afresh now: it may stay again.
      if (now && broke.has(now) && !recent.includes(now)) broke = new Set([...broke].filter((id) => id !== now));
      recent = afterSwitch({ recent, shown: now, held: tabs.held, ok: mayStay }, left);
      left = now;
    });
  });
  // A tab that dropped out comes back only when shown again.
  $effect(() => {
    const k = kept;
    untrack(() => {
      if (k.length !== recent.length || k.some((id, i) => id !== recent[i])) recent = k;
    });
  });

  /** The tab on screen, the one playing out of sight before it, and the ones asleep. In a fixed
   * order (by id), so a view never moves in the page. */
  const mounted = $derived.by(() => {
    const list: Tab[] = [];
    // V108-N21 Nothing plays or joins chat before the pick after a crash.
    if (resumeDialog.open) return list;
    const ids = new Set(kept);
    if (tabs.held && tabs.held !== shownTab && !tabs.popped.has(tabs.held)) ids.add(tabs.held);
    if (shownTab) ids.add(shownTab);
    for (const id of [...ids].sort()) {
      const t = tabs.tab(id);
      if (t) list.push(t);
    }
    return list;
  });

  /** A stream or video plays in the tab now, muted or not. */
  function playing(id: string): boolean {
    const view = document.querySelector(`[data-tab-view="${CSS.escape(id)}"]`);
    // V111-27 A view already off the page (a tab opened from outside the bar) falls back to what was seen.
    return seen.resolve(id, view ? playingNow(view.querySelectorAll<HTMLVideoElement>(PLAYERS)) : null);
  }

  /** The tab is in its own window, shows a stream there and that channel is live. */
  function playsElsewhere(id: string): boolean {
    const t = tabs.tab(id);
    return Boolean(t && tabs.popped.has(id) && tiles(t).some((x) => x.show.player && tabs.live[x.channel.id]?.stream));
  }
  /** 08 The miner works once an account has a GQL sign-in; until then it's greyed out (V102-20). */
  const canMine = $derived(accounts.any('miner'));
  /** 10 The stream manager shows once an account can run its own channel (D26). */
  const canManage = $derived(accounts.any('streamManager'));
  /** 1.26 Whispers show once the default account can whisper. */
  const canWhisper = $derived(accounts.can('whispers'));
  /** V108-GM Global mentions have their own view while that's how they're shown. */
  const hasGlobalTab = $derived(settings.v.highlights.global && settings.v.highlights.globalTab);
  /** The sheet is up: what's behind it can't be reached. */
  const overShown = $derived(over === 'whispers' ? canWhisper : over === 'mentions' ? hasGlobalTab : false);
  globalTab.start();
  $effect(() => globalTab.show(over === 'mentions'));
  $effect(() => {
    if (!hasGlobalTab && over === 'mentions') untrack(() => (over = null));
  });
  // V111-53 A feed tab's "Show in chat": the tab with that chat comes up first, over any sheet.
  $effect(() => {
    const a = chatJump.ask;
    if (!a || !currentWindow.isMain) return;
    untrack(() => {
      if (a.tab !== current || fixed || over || sheetPage || settingsOpen) open(a.tab);
    });
  });

  // Follow the active tab when an edit moves it, e.g. closing the shown tab.
  // V111-36 A tab opened from outside the bar (Add a tab) becomes active here, after the old one drew:
  // the hold is decided before `picked` changes, or the render in between drops the playing tab and
  // brings it back a moment later with a new player (a stall).
  $effect(() => {
    const active = tabs.active;
    if (!active) return;
    untrack(() => {
      if (!fixed && picked !== active) {
        const next = tabs.tab(active);
        switching(active, next && !tabs.popped.has(active) ? active : null);
      }
      picked = active;
    });
  });

  // The last tab closed: back to home.
  $effect(() => {
    if (!fixed && !tab) fixed = 'home';
  });

  // V106-26 The header divider's right edge, from the side bar's left, so a left tab bar ends
  // on the same line. Measured again when either changes size or the window does.
  let menus = $state<HTMLElement>();
  let sideBar = $state<HTMLElement>();
  let menusEdge = $state(0);
  // V116-15 A side bar's own width (dragged on its inner edge): the shown one while dragging,
  // else the stored one (0 = the default, a left bar lining up with the header divider).
  let sideLive = $state<number | null>(null);
  const sideW = $derived(sideLive ?? sideWidth(settings.v.appearance.tabSideWidth, sideBarWidth(side, menusEdge), width));
  const sideNow = () => sideBar?.querySelector<HTMLElement>('[data-tab-bar]')?.getBoundingClientRect().width ?? 0;
  function keepSideWidth(w: number) {
    void settings.patch('appearance', { tabSideWidth: w });
    sideLive = null;
  }
  $effect(() => {
    const el = menus;
    const bar = sideBar;
    if (!el || !bar) return;
    const measure = () => (menusEdge = el.getBoundingClientRect().right - bar.getBoundingClientRect().left);
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    ro.observe(bar);
    window.addEventListener('resize', measure);
    return () => {
      ro.disconnect();
      window.removeEventListener('resize', measure);
    };
  });

  // V110-N7 F5 reloads the shown tab, Ctrl+R every tab: chats rejoin, players reload. Never the page.
  const reloadGate = new PressGate(2000);
  function reloadTabs(scope: 'tab' | 'all') {
    // Over Settings the key only keeps WebView2 from reloading the page; the tabs are behind the sheet.
    if (keyHold.sheet) return;
    const picks = reloadPicks({
      scope,
      shown: shownTab && tab ? { id: tab.id, tiles: tiles(tab) } : undefined,
      tabs: tabs.list.map((t) => ({ id: t.id, tiles: tiles(t) })),
      chats: chatReloads.list(),
      players: playerReloads.list(),
    });
    if (scope === 'tab' && !(shownTab && tab && tiles(tab).some((t) => !t.feed))) return;
    if (!reloadGate.allow(performance.now())) return;
    for (const c of picks.chats) c.run();
    for (const p of picks.players) p.run();
    if (scope === 'all') void emit(RELOAD_ALL_EVENT).catch(() => {});
    toast.info(scope === 'tab' ? 'Tab reloaded.' : 'All tabs reloaded.', { key: 'tabs.reload' });
  }

  // V110-N8 Ctrl+F5 brought this page back: say so once.
  if (takeAppReloaded()) toast.info('App reloaded.', { key: 'app.reloaded' });

  useRootEffects();
  // V116-10 Only the main window says what plays; a popped-out tab never counts.
  if (currentWindow.isMain) useDiscordActivity(() => shownTab);
  useHotkeys({
    'tab.reload': () => reloadTabs('tab'),
    'tabs.reloadAll': () => reloadTabs('all'),
    'nav.home': () => show('home'),
    'nav.discover': () => show('discover'),
    'nav.miner': () => (canMine ? show('miner') : gate.ask('gql')),
    'nav.streamManager': () => canManage && show('streamManager'),
    'nav.whispers': () => canWhisper && toggleOver('whispers'),
    'nav.stats': () => show('stats'),
    'settings.open': toggleSettings,
    'window.pin': () => currentWindow.togglePin(),
    'tabs.switcher': () => (switcher = true),
    'tabs.new': () => openAdd(),
    'tabs.close': () => current && tabs.close([current]),
    'tabs.reopen': () => void tabs.reopen().then((id) => id && open(id)),
    'tabs.next': () => step(1),
    'tabs.prev': () => step(-1),
    'tabs.moveLeft': () => moveCurrent(-1),
    'tabs.moveRight': () => moveCurrent(1),
    'tabs.onlyLive': () => {
      const on = !settings.v.appearance.tabOnlyLive;
      void settings.patch('appearance', { tabOnlyLive: on });
      toast.info(on ? 'Only live tabs' : 'All tabs', { key: 'tabs.onlyLive' }); // V106 a-6
    },
    'tabs.lock': () => {
      const on = !settings.v.appearance.tabLock;
      void settings.patch('appearance', { tabLock: on });
      toast.info(on ? 'Tabs locked' : 'Tabs unlocked', { key: 'tabs.lock' });
    },
    'view.theatre': () => {
      const target = theatre.tile || !shownTab ? null : tab ? theatreTarget(tiles(tab).map((t) => ({ id: t.id, player: !t.feed && t.show.player })), heardTile(audioFocus.input(tab.id, streamIds(tab), tabs.liveStreamIds(tab)))) : null;
      if (theatre.tile) theatre.leave();
      else if (target && tab) audioFocus.enterTheatre(tab.id, target);
    },
    ...playerHotkeys,
  });

  $effect(() => {
    void miner.start();
  });

  // V1051-01 Rust plays the app's sounds; this window decodes a sound file the first time.
  $effect(() => {
    const off = soundIpc.onDecode((d) => void decodeSound(d));
    return () => void off.then((f) => f());
  });

  // V117-18 An action waiting for Twitch's request budget says so.
  $effect(() => {
    const off = watchTwitchBusy();
    return () => void off.then((f) => f());
  });

  // V104-01 "Open the Mentions tab" in Settings: the feed tab named Mentions, added if
  // there's none.
  $effect(() => {
    if (!mentionsTab.asks) return;
    untrack(async () => {
      const have = tabs.list.find((t) => tiles(t).some((x) => isMentionsFeed(x.feed)));
      const id = have?.id ?? (await tabs.apply({ op: 'addFeed', name: MENTIONS_FEED }));
      if (id) open(id);
    });
  });

  $effect(() => {
    void whispers.start();
  });

  // V102-20 A greyed-out tool's flag, in any window: Settings → Accounts on that sign-in.
  $effect(() => {
    const off = accountsIpc.onShowSignIn((kind, userId) => {
      manageAccounts();
      gate.shown(kind, userId);
    });
    return () => void off.then((f) => f());
  });

  // 1.26 Someone asked for a conversation: a name's menu, an inline line, `/w`.
  $effect(() => {
    if (whispers.asks) untrack(() => show('whispers'));
  });

  // 1.46 The shield on a chat here: that channel's mod view.
  $effect(() => {
    if (modviewPlace.asks) untrack(() => show('modview'));
  });

  // V114-27 A channel's About asked for a team's page: Discover shows it.
  $effect(() => {
    if (discover.reveal) untrack(() => show('discover'));
  });

  // V102-16 Views popped out of here, by route: what they were and where this window went.
  const docked = new Map<string, { view: Fixed | Over; at: Place }>();
  $effect(() => {
    const off = windowsIpc.onPanels((routes) => {
      for (const [route, d] of docked) {
        if (routes.includes(route)) continue;
        docked.delete(route);
        if (d.view === 'modview') modviewPlace.login = route.slice(route.indexOf('/') + 1);
        // Back where it was, unless you went somewhere else meanwhile.
        // V111-11 A sheet comes back too, unless something else is open over the window now.
        if (isHere(d.at) && (d.view !== 'whispers' && d.view !== 'mentions' ? true : !settingsOpen && !sheetPage && !over)) show(d.view);
      }
    });
    return () => void off.then((f) => f());
  });

  // V110-U43 A ticked raid went: the raided channel pops out.
  useRaidPop();

  // 2.2, 1.26 Toasts: a click opens the channel, the conversation or the link.
  $effect(() => {
    const open = notifyEvents.onOpen((o) => {
      if (o.kind === 'channel') void openLogin(o.login);
      else if (o.kind === 'tab') goToTab(o.login); // V108-C39
      else if (o.kind === 'background') void openLogin(o.login, { background: true });
      else if (o.kind === 'whisper') whispers.show(o.login);
      else if (o.kind === 'room') void popOut(roomRoute(o.login, null), `${o.login} chat`);
      else if (o.kind === 'drops') (canMine ? show('miner') : gate.ask('gql')); // V108-C37
      else if (o.kind === 'settings') openSettings(o.page);
      else if (o.kind === 'stats') (statsPlace.openPage(o.page), show('stats')); // V115-ST A milestone card opens its page.
      else follow(o.url, (l) => void openLogin(l));
    });
    return () => {
      void open.then((f) => f());
    };
  });

  // 1.58 A clip or VOD linked in a popped-out chat opens with the stream here.
  $effect(() => {
    const off = listen<{ tile: string; target: LinkTarget }>('tile:link', (e) => {
      const tab = tabs.tabOf(e.payload.tile);
      const tile = tab && tiles(tab).find((t) => t.id === e.payload.tile);
      if (!tab || !tile) return;
      openTarget(tile, e.payload.target);
      if (!tabs.popped.has(tab.id)) open(tab.id);
    });
    return () => void off.then((f) => f());
  });

  // S13 A plugin asks for a tab or a channel. A popped-out tab stays in its own window.
  $effect(() => {
    const off = pluginsIpc.onOpen((o) => {
      if (o.kind === 'channel') void openChannel({ show: open, account: () => accounts.current?.userId ?? null }, o.channel);
      else if (tabs.tab(o.id) && !tabs.popped.has(o.id)) open(o.id);
    });
    return () => void off.then((f) => f());
  });

  /** Where the main window was before the place it shows now. */
  let before: Place | null = null;

  function here(): Place | null {
    if (fixed) return { view: fixed };
    return current ? { tab: current } : null;
  }

  function isHere(p: Place): boolean {
    return 'tab' in p ? !fixed && current === p.tab : fixed === p.view;
  }

  // V107-R33 The mouse's back and forward buttons walk the places shown before.
  const nav = useNavHistory<Place>({
    same: (a, b) => ('tab' in a ? 'tab' in b && a.tab === b.tab : 'view' in b && a.view === b.view),
    here,
    ok: (p) => 'view' in p || (!!tabs.tab(p.tab) && !tabs.popped.has(p.tab)),
    go: (to) => ('tab' in to ? open(to.tab) : show(to.view)),
  });

  function moved() {
    const now = here();
    if (!now) return;
    before = now;
    nav.left(now);
  }

  function show(view: Fixed | Over) {
    if (view === 'whispers' || view === 'mentions') return openOver(view);
    settingsOpen = false;
    sheetPage = null;
    over = null;
    if (fixed !== view) moved();
    fixed = view;
    tabs.activate(null);
  }

  function open(id: string) {
    settingsOpen = false;
    sheetPage = null;
    over = null;
    if (fixed || current !== id) moved();
    // V107-H15 Taken before the old tab leaves the page.
    const typing = inOtherField(document.activeElement);
    picked = id;
    fixed = null;
    tabs.activate(id);
    focusTabChat(id, typing);
  }

  /** V110-F88 Back to where you were before `view`, or home if that was `view` itself or a tab that's gone. */
  function goBack(view: Fixed) {
    const back = before && !('view' in before && before.view === view) ? before : { view: 'home' as const };
    if ('tab' in back && tabs.tab(back.tab) && !tabs.popped.has(back.tab)) open(back.tab);
    else show('view' in back ? back.view : 'home');
  }

  /** V111-11 The whisper and mentions buttons and Ctrl+5 open the sheet; again, it closes. Opening one closes the other, Settings and the cosmetics pages. */
  function toggleOver(view: Over) {
    if (over === view) over = null;
    else openOver(view);
  }
  function openOver(view: Over) {
    if (theatre.tile) theatre.leave();
    settingsOpen = false;
    sheetPage = null;
    over = view;
    viewSheet().catch(() => {
      over = null;
      toast.error('Couldn’t open that. Try again.', { key: 'sheet.load' });
    });
  }
  /** V108-S1 Settings over where you are, on `page` if given. Theatre ends, as it did when they took the window. */
  function openSettings(page?: string) {
    if (page) settingsSection = page;
    if (theatre.tile) theatre.leave();
    sheetPage = null;
    over = null;
    settingsOpen = true;
    // The sheet's chunk failed to load: no sheet, so nothing may stay inert behind it.
    settingsSheet().catch(() => {
      settingsOpen = false;
      toast.error('Couldn’t open Settings. Try again.', { key: 'settings.load' });
    });
  }
  /** V109-B15 The 7TV and cyex cosmetics pages, V109-C04 the creator dashboard: a sheet like Settings. */
  function openSheetPage(page: SheetPage) {
    settingsOpen = false;
    over = null;
    sheetPage = page;
  }
  function toggleSettings() {
    if (settingsOpen) settingsOpen = false;
    else openSettings();
  }

  /** V102-16 Pops a view out of here and goes back to where you were before it; when its
   * window closes the view comes back, if you're still there. */
  async function popOutView(view: Fixed | Over, route: string, title?: string) {
    if (!(await popOut(route, title))) return;
    if (view === 'whispers' || view === 'mentions') over = null;
    else goBack(view);
    docked.set(route, { view, at: here() ?? { view: 'home' } });
  }

  /** Next or previous visible tab, wrapping around. */
  function step(by: number) {
    const next = stepTab(tabs.shownIds(current), current, by, true);
    if (next) open(next);
  }

  /** V108-F07 Moves the open tab one place along the bar. */
  function moveCurrent(by: number) {
    if (settings.v.appearance.tabLock) return; // V109-U05
    const slot = current ? moveSlot(tabs.list, current, by) : null;
    if (current && slot) void tabs.apply({ op: 'move', tab: current, ...slot });
  }

  /** V108-C39 Switches to the tab that shows a channel; a new one if it closed since the card. */
  function goToTab(login: string) {
    const id = tabHolding(tabs.list.map((t) => ({ id: t.id, logins: tiles(t).map((x) => x.channel.login) })), login);
    if (id) open(id);
    else void openLogin(login);
  }

  /** Opens a channel by login, as a tab of its own. */
  async function openLogin(login: string, how: OpenHow = {}) {
    try {
      const c = (await tabsIpc.lookup(login)).find((x) => x.login === login.toLowerCase());
      if (!c) return toast.error(`No channel called ${login}.`);
      await openChannel({ show: open, account: () => accounts.current?.userId ?? null }, c, how);
    } catch (e) {
      toast.error(errorText(e, 'open that channel'));
    }
  }

  function manageAccounts() {
    openSettings('accounts');
  }

  /** V106-17 */
  function streamerSettings() {
    openSettings('streamer');
    streamer.closeBar();
  }

  const ownLive = $derived(!!(accounts.current && tabs.live[accounts.current.userId]?.stream));
  const streamerDot = $derived(streamer.active && !(currentWindow.isMain && streamer.bar) ? (ownLive ? 'live' : 'on') : 'off');

  function minerSettings() {
    openSettings('miner');
  }

  /** V115-ST8/ST10 What the Stats view opens: tabs, a VOD at a spot, clips. */
  const statsNav = {
    show: (id: string) => open(id),
    account: () => accounts.current?.userId ?? null,
    resolve: async (login: string) => (await tabsIpc.lookup(login)).find((x) => x.login === login.toLowerCase()) ?? null,
    lookup: statsLookups,
  };

  // V115-ST16 "See stats" on a tab's menu.
  $effect(() => {
    if (statsPlace.asked) untrack(() => show('stats'));
  });

  /** U4 Why streamer mode is on (or was turned off) and what a click does. */
  const streamerHint = $derived(
    !streamer.active
      ? 'Turned off by hand. Click to turn it back on.'
      : streamer.state.forced
        ? 'Turned on by hand. Click to turn it off.'
        : streamer.state.appRunning
          ? 'Your streaming app is running, so links, pictures and mod actions stay off your stream. Click to turn it off for now.'
          : 'Links, pictures and mod actions stay off your stream. Click to turn it off for now.',
  );

  const popOutManager = () => void popOutView('streamManager', 'streammanager');
  const popOutWhispers = (login: string | null) =>
    void popOutView('whispers', login ? `whispers/${login}` : 'whispers');
  function popOutModview() {
    const login = modviewPlace.login;
    if (login) void popOutView('modview', modviewRoute(login), `Mod view · ${login}`);
  }
</script>

{#if place === 'above'}
  <!-- V110-U54 First in the page, so it steps out of a tab view before that view changes. -->
  <AboveBar
    {current}
    onopen={open}
    tab={shownTab && !resumeDialog.open ? tab : undefined}
    slots={barSlots}
    {chromeSlot}
    {rowSlot}
    park={barPark}
    theatre={theatreOn}
    {width}
    {height}
    inert={settingsOpen || overShown}
  />
{/if}

<WindowChrome overlay={theatreOn} shown={theatreBar.shown}>
  {#snippet start()}
    {#if !theatreOn}
    <nav class="fixed-tabs" bind:this={menus}>
      <IconButton
        icon="house"
        label="Home"
        hint="Channels you follow, live ones first."
        active={fixed === 'home'}
        onclick={() => show('home')}
      />
      <IconButton
        icon="compass"
        label="Discover"
        hint="Find new streams and categories."
        active={fixed === 'discover'}
        onclick={() => show('discover')}
      />
      <IconButton
        icon="pickaxe"
        label="Miner"
        hint={miner.mining.length ? `Mining ${miner.mining.join(' and ')}.` : 'Collects channel points while you do other things.'}
        active={fixed === 'miner'}
        badge={miner.mining.length > 0}
        lock={canMine ? null : 'gql'}
        onclick={() => show('miner')}
      />
      <IconButton icon="chartBar" label="Stats" hint="Your watch time, streams and chat." active={fixed === 'stats'} onclick={() => show('stats')} />
      {#if canManage}
        <IconButton
          icon="radio"
          label="Stream manager"
          hint="Run your own stream: title, ads, polls, raids and more."
          active={fixed === 'streamManager'}
          onclick={() => show('streamManager')}
        />
      {/if}
    </nav>
    {#if place === 'chrome'}<TabBar chrome {current} onopen={open} />{/if}
    {#if place === 'above'}<div class="bar-slot" bind:this={chromeSlot}></div>{/if}
    {/if}
  {/snippet}
  {#snippet end()}
    {#if !theatreOn}
    <!-- V110-F90 First in the group: when it appears the buttons to its right stay where they are. -->
    <UpdateBadge />
    {#if streamer.active || streamer.state.forced}
      <IconButton
        icon="eyeOff"
        label={streamer.active ? 'Streamer mode is on' : 'Streamer mode is off for now'}
        hint={streamerHint}
        active={streamer.active}
        onclick={() => streamer.toggle()}
      />
    {/if}
    <!-- V119-37 Left of Search: the buttons to its right stay where they are when it comes and goes.
         A window narrower than its minimum (zoomed in) has no room for one more: the tab menu has it. -->
    {#if tab && width >= 680}<LayoutButton {tab} />{/if}
    <IconButton icon="search" label="Go to" hint="Jump to a tab or open a channel (Ctrl+K)." onclick={() => (switcher = true)} />
    <BellButton onchannel={(l) => void openLogin(l)} />
    {#if canWhisper}
      <div class="with-count" data-whispers-toggle>
        <IconButton
          icon="whisper"
          label="Whispers"
          hint={whispers.state.unread ? `${whispers.state.unread} unread` : 'Your whispers (Ctrl+5).'}
          active={over === 'whispers'}
          expanded={over === 'whispers'}
          onclick={() => toggleOver('whispers')}
        />
        {#if whispers.state.unread}<span class="count">{whispers.state.unread > 99 ? '99+' : whispers.state.unread}</span>{/if}
      </div>
    {/if}
    {#if hasGlobalTab}
      <div class="with-count">
        <IconButton
          icon="at"
          label="Global mentions"
          hint={globalTab.unread ? `${globalTab.unread} new` : 'Your global words, from every chat.'}
          active={over === 'mentions'}
          onclick={() => toggleOver('mentions')}
        />
        {#if globalTab.unread}<span class="count">{globalTab.unread > 99 ? '99+' : globalTab.unread}</span>{/if}
      </div>
    {/if}
    <ConnectionCounter />
    <AccountMenu onmanage={manageAccounts} onsubs={() => show('subs')} oncosmetics={() => openSheetPage('cosmetics')} oncyex={() => openSheetPage('cyex')} ondashboard={() => openSheetPage('dashboard')} active={sheetPage !== null} streamer={streamerDot} />
    <IconButton icon="settings" label="Settings" hint="Everything you can change (Ctrl+,)." active={settingsOpen} onclick={toggleSettings} />
    {/if}
  {/snippet}
</WindowChrome>
{#if currentWindow.isMain && streamer.bar}<StreamerBar onsettings={streamerSettings} narrow={width < 420} />{/if}

<svelte:window bind:innerWidth={width} bind:innerHeight={height} />

{#snippet broken(reset: () => void)}
  <EmptyState icon="alert" text="Couldn’t show this.">
    <Button small onclick={reset}>Try again</Button>
  </EmptyState>
{/snippet}

{#if place === 'row' && !theatreOn}
  <div class="tab-row" inert={settingsOpen || overShown}>
    <TabBar {current} onopen={open} />
  </div>
{:else if place === 'above' && !theatreOn}
  <!-- V110-U54 Empty unless the "Above chat" bar is here (narrow window). -->
  <div class="tab-row above-row" inert={settingsOpen || overShown} bind:this={rowSlot}></div>
{/if}
<div class="bar-slot" bind:this={barPark}></div>

<div class="body {side}" inert={settingsOpen || overShown}>
  {#if (place === 'bottom' || place === 'left' || place === 'right') && !theatreOn}
    <div class="side-bar" bind:this={sideBar}>
      <TabBar vertical={side !== 'bottom'} width={sideW} {current} onopen={open} />
      {#if (place === 'left' || place === 'right') && !settings.v.appearance.tabLock}
        <SideGrip
          side={place}
          current={sideNow}
          win={width}
          onlive={(w) => (sideLive = w)}
          oncommit={keepSideWidth}
          onreset={() => keepSideWidth(0)}
        />
      {/if}
    </div>
  {/if}
  <main>
    {#each mounted as t (t.id)}
      <div class="slot" class:away={t.id !== shownTab}>
        <!-- One tab failing to draw shows that, not a blank window. -->
        <svelte:boundary
          onerror={(e) => {
            console.error('tab', e);
            broke = new Set(broke).add(t.id);
          }}
        >
          <TabView
            tab={t}
            background={t.id !== shownTab && t.id === tabs.held}
            asleep={t.id !== shownTab && t.id !== tabs.held}
            onsignin={manageAccounts}
          />
          {#snippet failed(_e, reset)}{@render broken(reset)}{/snippet}
        </svelte:boundary>
      </div>
    {/each}
    {#if tab}
      {#if tabs.popped.has(tab.id)}
        <PoppedOut {tab} />
      {/if}
    {:else}
      <!-- A view failing to draw shows that; another view starts clean. -->
      {#key fixed}
        <svelte:boundary onerror={(e) => console.error('view', e)}>
          {#if fixed === 'modview' && modviewPlace.login}
            {#key modviewPlace.login}
              <ModViewPanel route={modviewRoute(modviewPlace.login)} onpopout={popOutModview} />
            {/key}
          {:else if fixed === 'discover'}
            <DiscoverView onopen={open} />
          {:else if fixed === 'miner' && canMine}
            {#await minerView() then { default: MinerView }}<MinerView onsettings={minerSettings} />{/await}
          {:else if fixed === 'stats'}
            {#await statsView() then { default: StatsView }}<StatsView onsettings={() => openSettings('stats')} nav={statsNav} />{/await}
          {:else if fixed === 'streamManager' && canManage}
            <StreamManagerView onpopout={popOutManager} onsignin={manageAccounts} />
          {:else if fixed === 'subs'}
            {#await subsView() then { default: SubsView }}
              <SubsView onchannel={(c) => void openChannel({ show: open, account: () => accounts.current?.userId ?? null }, c)} onsignin={manageAccounts} />
            {/await}
          {:else}
            <HomeView onopen={open} ondiscover={() => show('discover')} onsignin={manageAccounts} />
          {/if}
          {#snippet failed(_e, reset)}{@render broken(reset)}{/snippet}
        </svelte:boundary>
      {/key}
    {/if}
  </main>
</div>

{#if settingsOpen}
  {#await settingsSheet() then { default: SettingsSheet }}
    <SettingsSheet bind:section={settingsSection} onclose={() => (settingsOpen = false)} />
  {:catch}<!-- openSettings closes it and says so -->
  {/await}
{/if}
{#if over && overShown}
  {#await viewSheet() then { default: ViewSheet }}
    <!-- Keyed: switching between the two is a new sheet, with focus taken again. -->
    {#key over}
      <ViewSheet kind={over} onclose={() => (over = null)} onpopout={popOutWhispers} onsignin={manageAccounts} />
    {/key}
  {:catch}<!-- openOver closes it and says so -->
  {/await}
{/if}
{#if sheetPage}
  {#await sheetFrame() then { default: Sheet }}
    <Sheet label={SHEET_LABELS[sheetPage]} onclose={() => (sheetPage = null)}>
      {#if sheetPage === 'dashboard'}
        {#await dashboardView() then { default: CreatorDashboard }}<CreatorDashboard />{/await}
      {:else if sheetPage === 'cyex'}
        {#await cyexView() then { default: CyexView }}<CyexView />{/await}
      {:else}
        {#await cosmeticsView() then { default: CosmeticsView }}<CosmeticsView onclose={() => (sheetPage = null)} />{/await}
      {/if}
    </Sheet>
  {/await}
{/if}
{#if switcher}
  <Switcher
    onopen={open}
    onview={(v) => (v === 'settings' ? openSettings() : v === 'cosmetics' || v === 'cyex' || v === 'dashboard' ? openSheetPage(v) : show(v))}
    onsettings={openSettings}
    onclose={() => (switcher = false)} />
{/if}
<TabOverlays onopen={open} />
{#if resumeDialog.open}<ResumeDialog />{/if}
<!-- V116-SG3 Subscribe and gift, from a stream header or /sub, /gift. -->
{#if shopState.open}{#key shopState.open}<ShopDialog open={shopState.open} />{/key}{/if}
<PageSignIn />
<!-- V110-F50 Last in Tab order, drawn in the title bar. -->
<WindowControls overlay={theatreOn} shown={theatreBar.shown} theatre={theatreOn} onleavetheatre={() => theatre.leave()} />
<!-- V101-26 Kept on screen in fullscreen. -->
<div class="layers" use:followFullscreen>
  <MenuHost />
  <TooltipHost />
  <UnlockDialog />
  {#if settings.v.highlights?.duplicatesAsked === false}<DuplicatesDialog />{/if}
  <Toasts />
  <NoticeCards />
</div>

<style>
  .layers {
    display: contents;
  }
  /* Spans every tab row; the buttons stay on the first. */
  .fixed-tabs {
    display: flex;
    align-self: stretch;
    align-items: flex-start;
    gap: 2px;
    padding: 3.5px 8px 0 0;
    margin-right: 4px;
    border-right: 1px solid var(--border);
  }
  /* V109-F84 Forced colours drop the tint: the open one gets a Highlight outline. */
  @media (forced-colors: active) {
    .fixed-tabs :global(.icon-btn.active) {
      outline: 2px solid Highlight;
      outline-offset: -2px;
    }
  }
  /* V101-19 Up to the window's top edge. */
  .fixed-tabs :global(.icon-btn::after) {
    content: '';
    position: absolute;
    inset: -3.5px 0;
  }
  .with-count {
    position: relative;
  }
  .count {
    position: absolute;
    top: 1px;
    right: 0;
    min-width: 15px;
    height: 15px;
    padding: 0 4px;
    border-radius: var(--r-pill-8);
    background: var(--accent);
    color: var(--accent-ink);
    font-size: 10px;
    font-weight: 700;
    line-height: 15px;
    text-align: center;
    pointer-events: none;
    box-shadow: 0 0 0 2px var(--bg);
  }
  .body {
    flex: 1;
    display: flex;
    min-height: 0;
  }
  .body.right {
    flex-direction: row-reverse;
  }
  .body.bottom {
    flex-direction: column-reverse;
  }
  .side-bar {
    position: relative;
    display: flex;
    min-height: 0;
    background: var(--page);
  }
  .left .side-bar {
    border-right: 1px solid var(--border);
  }
  .right .side-bar {
    border-left: 1px solid var(--border);
  }
  .bottom .side-bar {
    padding: 3px 6px;
    border-top: 1px solid var(--border);
  }
  /* F03 Top tabs in a narrow window: a full-width row under the title bar. */
  .tab-row {
    display: flex;
    flex-direction: column;
    flex: none;
    padding: 0 6px;
    background: var(--page);
    border-bottom: 1px solid var(--border);
  }
  /* V110-U54 Where the "Above chat" bar goes at the top, and where it waits floating or hidden. */
  .bar-slot {
    display: contents;
  }
  .above-row:empty {
    display: none;
  }
  main {
    flex: 1;
    display: flex;
    min-width: 0;
    min-height: 0;
  }
  .slot {
    flex: 1;
    display: flex;
    min-width: 0;
    min-height: 0;
  }
  /* V102-15 Playing out of sight; V114-M52 asleep. */
  .away {
    display: none;
  }
</style>
