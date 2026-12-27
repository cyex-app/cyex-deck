<!-- A channel's chat (1.8, 1.9): header with room modes and status, pinned message,
     messages, message box. The header carries the tile's buttons and drag handle. -->
<script module lang="ts">
  import { isVisible } from '../../lib/visible';
  import { setChats } from '../tabs/focusChat';

  const views = new Set<HTMLElement>();
  let lastUsed: HTMLElement | null = null;

  /** The chat a chat hotkey is for: the focused one, else the last one used, else the first on screen. */
  function hotkeyTarget(): HTMLElement | null {
    const shown = [...views].filter((v) => isVisible(v));
    const focused = shown.find((v) => v.contains(document.activeElement));
    return focused ?? (lastUsed && shown.includes(lastUsed) ? lastUsed : (shown[0] ?? null));
  }
  setChats(() => {
    const first = hotkeyTarget();
    return first ? [first, ...[...views].filter((v) => v !== first && isVisible(v))] : [];
  });
</script>

<script lang="ts">
  import { onDestroy, tick, untrack, type Snippet } from 'svelte';
  import { chatJump } from './chatJump.svelte';

  import Button from '../../components/Button.svelte';
  import Icon from '../../components/Icon.svelte';
  import { everyShown, onShown, pageHidden } from '../../lib/awake';
  import IconButton from '../../components/IconButton.svelte';
  import Popover from '../../components/Popover.svelte';
  import ViewerChart from '../channel/ViewerChart.svelte';
  import { closeMenu, openMenu } from '../../components/menu.svelte';
  import { MORE_DEF, type MoreCtx } from '../../components/menus/defs/more';
  import { MODES_DEF } from '../../components/menus/defs/modes';
  import ModeLengthDialog from './ModeLengthDialog.svelte';
  import { activeModes, canSetModes, lastModes, lengthStart, modeCommand, rememberMode, withChange, type LengthKind, type ModeChange } from './roomModes';
  import type { TileCtx } from '../../components/menus/defs/tile';
  import { menuEntries } from '../../components/menus/use';
  import { copy } from '../../lib/clipboard';
  import { systemIpc } from '../../ipc/system';
  import { tooltip } from '../../components/tooltip.svelte';
  import type { ChatMessage } from '../../ipc/bindings/ChatMessage';
  import type { ConnStatus } from '../../ipc/bindings/ConnStatus';
  import type { LinkTarget } from '../../ipc/bindings/LinkTarget';
  import type { UiAction } from '../../ipc/bindings/UiAction';
  import { openVote } from '../streammanager/votePanels.svelte';
  import { chatIpc } from '../../ipc/chat';
  import { chatxIpc } from '../../ipc/chatx';
  import { errorText } from '../../lib/errors';
  import { formatNumber } from '../../lib/format';
  import { lockFor } from '../../lib/gate';
  import { bindingOf, useHotkeys } from '../../lib/hotkeys.svelte';
  import { settings } from '../../lib/settings.svelte';
  import { toast } from '../../lib/toast.svelte';
  import { chatReloads } from '../tabs/reload';
  import { recordingStopText, recordingWarnText } from './recordingStop';
  import { editDone, editsDone } from '../emotes/edit/run'; // I106-3, V111-03
  import { catalogs } from './catalog.svelte';
  import ChatInput from './ChatInput.svelte';
  import { filtersEntry } from '../../components/menus/filtersRow';
  import CosmeticsPopup from '../cosmetics/CosmeticsPopup.svelte';
  import { rolesRoute } from './roleList';
  import { popOut } from '../../app/panels';
  import EventsButton from './EventsButton.svelte';
  import HypeTrain from './HypeTrain.svelte';
  import HypeUnlock from './HypeUnlock.svelte';
  import { runEntry, toItems, userMenus } from './menus.svelte';
  import MessageList from './MessageList.svelte';
  import PinnedBanner from './PinnedBanner.svelte';
  import RaidBanner from './RaidBanner.svelte';
  import TogetherBar from '../tabs/TogetherBar.svelte';
  import { raids } from './raids.svelte';
  import RateMeter from './RateMeter.svelte';
  import { hiddenCount, inSharedSession, listNames } from './sharedChat';
  import type { SharedParticipant } from '../../ipc/bindings/SharedParticipant';
  import { ChatRoom } from './room.svelte';
  import { chatAsleep } from './chatKept';
  import { closeSearch, openSearch, searchAway } from './searchWindows.svelte';
  import ViewerList from './ViewerList.svelte';
  import { votes } from './votes.svelte';
  import VotesBanner from './VotesBanner.svelte';
  import LiveChatBar from './LiveChatBar.svelte';
  import { accounts } from '../../lib/accounts.svelte';
  import { unlock } from '../unlock/unlock.svelte';
  import { may, whose } from '../modview/may';
  import { mods } from '../modview/moderation.svelte';
  import { modviewPlace } from '../modview/where.svelte';
  import { pluginItems } from '../plugins/pluginMenus';
  import { plugins } from '../plugins/plugins.svelte';
  import { pluginsIpc } from '../../ipc/plugins';
  import ResubBanner from '../subs/ResubBanner.svelte';
  import StreakShare from './StreakShare.svelte';
  import type { SendOverride } from './sendOverride';
  import SubDialog from '../subs/SubDialog.svelte';
  import { parseGift } from '../subs/shop';
  import { shopState } from '../subs/shopState.svelte';
  import type { TabLook } from '../../ipc/bindings/TabLook';
  import { lookVars } from '../tabs/look';
  import { setEmoteDraw } from '../emotes/emoteDraw';
  import { redrawLines } from '../../lib/redrawLines';
  import { tabs } from '../tabs/tabs.svelte';
  import { knownLastStream, loadLastStream } from '../channel/channelInfo.svelte';
  import { liveTip, offlineTip } from '../channel/channelTip';
  import { whoName } from '../../lib/who.svelte';

  interface Props {
    login: string;
    /** Display name for the header. */
    name?: string;
    /** User id of the reading account; `null` reads anonymously. */
    account: string | null;
    /** Keeps the last-read line (C5) across tab switches. */
    readKey?: string;
    /** Buttons at the end of the header. */
    actions?: Snippet;
    onheaderdown?: (e: PointerEvent) => void;
    onsignin?: () => void;
    /** Clips and VODs linked in chat open here (1.19, 1.20, P7). */
    onlink?: (target: LinkTarget) => void;
    /** F3 Filter ids this chat shows messages through, and where a change goes. */
    filters?: string[];
    onfilters?: (ids: string[]) => void;
    /** `/popout` (1.58). */
    onpopout?: () => void;
    /** U7 Opens this chat as an overlay. */
    onoverlay?: () => void;
    /** V101-21 A tiled tab's entries for this tile, after the chat's in its one menu. */
    tileMenu?: () => TileCtx;
    /** V102-26 The shield: in a tab it opens the mod view in the tab, open (`modviewOpen`)
     * it closes it. `null` leaves it out (the mod view's own chat). By default it opens the
     * mod view next to the tabs or in its own window (V102-16). */
    onmodview?: (() => void) | null;
    modviewOpen?: boolean;
    /** V103-22 The mod view's or the stream manager's own chat: it follows the channel's
     * regular chats and doesn't count as one. */
    follows?: boolean;
    /** V106-18 Channel id: shows the viewers chart button (live, and no stream header on this tile). */
    chart?: string;
    /** V108-N19 The tab's own text and emote size over Settings. */
    look?: TabLook;
    /** V110-N7 The tile this chat sits in, so F5 / Ctrl+R can rejoin it. */
    tile?: string;
  }

  let {
    login,
    name,
    account,
    readKey,
    actions,
    onheaderdown,
    onsignin = () => {},
    onlink,
    filters = [],
    onfilters,
    onpopout,
    onoverlay,
    tileMenu,
    onmodview = () => modviewPlace.open(login),
    modviewOpen = false,
    follows = false,
    chart,
    look,
    tile,
  }: Props = $props();

  // A chat view shows one channel for its whole life; a different one is a new view.
  // svelte-ignore state_referenced_locally
  const room = new ChatRoom(login);
  // A filter change keys a new view, so the list it opened with stays right.
  // svelte-ignore state_referenced_locally
  void room.open(account, filters, follows).then(() => {
    if (room.view) chatxIpc.recording(room.view).then((r) => (recording = r)).catch(() => {});
  });
  void catalogs.loadGlobal();
  // svelte-ignore state_referenced_locally
  const releaseCatalog = catalogs.loadChannel(login);
  // svelte-ignore state_referenced_locally
  votes.watch(login);
  onDestroy(() => {
    closeSearch(room.view);
    room.close();
    releaseCatalog();
  });

  // V116-01 A tab kept asleep (V114-M52) or playing out of sight keeps this view open; Rust hears
  // that nobody sees it, so its tab still lights up on new lines and mentions.
  const asleep = chatAsleep();
  // V116-09 A window nobody can see (minimized, in the tray) is not looking at its chat either:
  // even the tab in front lights up, and the mark clears when the window shows again.
  let hidden = $state(pageHidden());
  $effect(() => onShown((h) => (hidden = h)));
  $effect(() => {
    if (room.view) room.setAway(asleep() || hidden);
  });

  /** V113-25 The sizes its emotes draw at, for their file pick. */
  setEmoteDraw(() => ({ scale: (look?.emoteSize ?? settings.v.chat.emoteSize) / 100 }));

  // V113-25 A tab's own sizes changed: its lines off screen draw once at them.
  $effect(() => {
    void [look?.chatSize, look?.emoteSize];
    untrack(() => redrawLines());
  });

  /** V108-N19 */
  const lookStyle = $derived(
    Object.entries(lookVars(look))
      .map(([k, v]) => `${k}:${v}`)
      .join(';') || undefined,
  );

  let el = $state<HTMLElement>();
  /** V101-35 The viewer list shows instead of the messages. */
  let viewers = $state(false);
  /** V108-F60n Under this the header keeps the channel name's room: Viewers moves into ⋯. */
  let chatW = $state(0);
  const tight = $derived(chatW > 0 && chatW < 280);
  let chartOpen = $state(false);
  let input = $state<ChatInput>();
  let replyTo = $state<ChatMessage | null>(null);
  /** V113-07 The resub share takes over the message box's send while it is open. */
  let sendOverride = $state<SendOverride | null>(null);
  /** V114-05 The resub banner is up: the watch streak banner waits until it's shared or dismissed. */
  let resubUp = $state(false);
  /** V111-33 The search is a window of its own (one per chat) showing the chat as it was when it opened. */
  function search(query = '', all?: boolean) {
    openSearch({ view: room.view, channel: login, account: account ?? null, query, all, lines: () => room.messages });
  }
  // V111-33 Its search window hides while this chat's tab is not shown.
  $effect(() => {
    if (!el) return;
    const me = el;
    const view = room.view;
    const sync = () => searchAway(view, !me.checkVisibility({ visibilityProperty: true }));
    const ro = new ResizeObserver(sync);
    const io = new IntersectionObserver(sync);
    ro.observe(me);
    io.observe(me);
    return () => {
      ro.disconnect();
      io.disconnect();
    };
  });
  let recording = $state(false);
  /** 1.28 The subscribe dialog is open. */
  let subscribing = $state(false);

  $effect(() => {
    if (!el) return;
    const me = el;
    views.add(me);
    return () => {
      views.delete(me);
      if (lastUsed === me) lastUsed = null;
    };
  });

  $effect(() => {
    let stop: (() => void) | undefined;
    let gone = false;
    void chatxIpc
      .onRecording((e) => {
        if (e.channel !== login) return;
        recording = e.recording;
        const why = recordingStopText(e);
        if (why) toast.info(why);
        // V110-A27 Past 1 GB: a warning with a quick Stop, once per recording.
        const warn = recordingWarnText(e);
        if (warn)
          toast.info(warn, {
            key: `recording-warn-${login}`,
            action: { label: 'Stop', run: () => void chatxIpc.record(room.view, false).catch(() => {}) },
          });
      })
      .then((u) => (gone ? u() : (stop = u)));
    return () => {
      gone = true;
      stop?.();
    };
  });

  $effect(() => userMenus.track());

  const mine = (run: () => unknown) => () => (hotkeyTarget() === el ? run() : false);
  let msgs = $state<MessageList>();
  useHotkeys({
    'chat.search': mine(() => search()),
    'chat.searchAll': mine(() => search('', true)),
    // V108-F54 Keyboard line selection; the list takes the keys while a line is picked.
    'chat.lineUp': (e) => mine(() => msgs?.pickLine(-1, e.repeat) ?? false)(),
    'chat.lineDown': (e) => mine(() => msgs?.pickLine(1, e.repeat) ?? false)(),
    'chat.similar': mine(() => {
      const hide = !settings.v.highlights.similar.hide;
      void settings.patch('highlights', { similar: { hide } });
      toast.info(hide ? 'Near-duplicates hidden' : 'Near-duplicates shown');
    }),
  });

  // V1051-03 /cosmetics
  let cosmeticsOpen = $state(false);
  function closeCosmetics() {
    cosmeticsOpen = false;
    input?.focus();
  }

  function onaction(a: UiAction, retried = false) {
    if (a.type === 'search') search(a.query);
    else if (a.type === 'cosmetics') cosmeticsOpen = true;
    // V108-C26 /mods, /vips, /roles. V108-C27 A card in its own window, in any chat.
    // V110-C67 `/roles forsen` lists another channel.
    else if (a.type === 'roles') {
      const target = a.channel ?? login;
      void popOut(rolesRoute(target, a.role ?? null, account ?? null), `#${target}`);
    }
    else if (a.type === 'sevenTvSignIn') {
      // /paint, /badge, /combo while signed out of 7TV: the sign-in pop-up, then the command again.
      if (retried || !account) toast.error('Sign in to 7TV first: /cosmetics.');
      else unlock.ask('seventv', account, { again: a.again, after: (done) => done.includes('seventv') && retry(a.command) });
    }
    else if (a.type === 'sevenTvEdited') {
      // I106-3 /add, /remove, /rename: the Undo toast; the chat line came from the edit.
      if (account) editDone(account, login, a.op, a.done);
    }
    else if (a.type === 'sevenTvRemoved') {
      // V111-03 /remove with several names: one toast and one Undo for all.
      if (account) editsDone(account, login, a.line, a.dones);
    }
    // V110-N13 /poll, /prediction (typed or from a menu entry): the floating panel for this
    // chat's channel (Rust checked the role).
    else if (a.type === 'poll' || a.type === 'prediction') {
      if (account) openVote(a.type, login, account, a.question);
    }
    // V111-56 /copy (Chatterino's), typed or from a menu entry.
    else if (a.type === 'copy') void copy(a.text, 'Text');
    // V116-SG2 /sub, /subscribe, /gift (Rust checked the sign-in and that the channel has subs).
    else if (a.type === 'shop') {
      if (!account) return;
      if (!a.gift) shopState.show(account, a.channel, { tab: 'subscribe' });
      else {
        const ask = parseGift(a.args);
        if ('error' in ask) toast.error(ask.error);
        else shopState.show(account, a.channel, ask);
      }
    }
    else if (a.type === 'popout') {
      if (onpopout) onpopout();
      else toast.info('Only a chat next to a stream pops out.');
    }
  }

  function retry(command: string) {
    chatIpc
      .send(room.view, command)
      .then((r) => r && onaction(r, true))
      .catch((e) => toast.error(errorText(e)));
  }

  const translating = $derived(settings.v.chat.translateChats.includes(login));
  const muted = $derived(settings.v.highlights.muted.includes(login));
  // 1.46 The shield shows only when this account moderates here.
  const modRole = $derived(mods.role(account, login));
  const caps = $derived(mods.caps(account, login));
  const modMode = $derived(mods.modMode(login));

  /** Adds or removes this chat from a list setting. */
  const toggled = (list: string[], on: boolean) => (on ? [...list, login] : list.filter((l) => l !== login));

  function record() {
    chatxIpc
      .record(room.view, !recording)
      .then((r) => {
        recording = r;
        toast.info(r ? 'Recording this chat' : 'Recording saved. Find it in Settings → Recordings.');
      })
      .catch((e) => toast.error(errorText(e)));
  }

  function more(e: MouseEvent) {
    const defs = settings.v.highlights.filters;
    const flip = (id: string) => onfilters?.(filters.includes(id) ? filters.filter((f) => f !== id) : [...filters, id]);
    const own = userMenus.current.channel;
    const ctx = { login, userId: null, display: name ?? login, msgId: null, msg: null, msgTime: null };
    // V101-30 Actions first, then switches; the search key is the one bound in Hotkeys.
    // V110-U66 What shows and where comes from the chat menu's layout (Settings › Menus).
    const menu: MoreCtx = {
      tight,
      viewers,
      recording,
      searchHint: bindingOf('chat.search'),
      // V102-20 Greyed out with its flag until the account can.
      subscribe: account
        ? {
            // V116-26 Without the Twitch sign-in: "Payments and subs" and its Unlock; the shop asks for
            // the app window's login itself at Continue.
            lock: lockFor(accounts.can('wallet', account), 'pay') ?? lockFor(accounts.can('subs', account), 'gql'),
            unlock: () => unlock.ask('twitch', account),
            run: () => (subscribing = true),
          }
        : null,
      overlay: onoverlay ? { run: onoverlay } : null,
      translating,
      muted,
      filters: onfilters ? filtersEntry(defs, filters, flip) : null,
      popOut: onpopout ? { run: onpopout } : null,
      // S1 Your entries.
      entries: own.length ? toItems(own, (cmd) => runEntry(room.view, cmd, ctx, onaction)) : [],
      // S9 Entries plugins put in a chat's menu.
      plugins: pluginItems(plugins.menus, 'chat', null, (p) =>
        pluginsIpc.runMenu(room.view, p.plugin, p.index, null).catch((err) => toast.error(errorText(err))),
      ),
      tile: tileMenu ? tileMenu() : null,
      act: {
        viewers: () => (viewers = !viewers),
        search: () => search(),
        record,
        translate: () => void settings.patch('chat', { translateChats: toggled(settings.v.chat.translateChats, !translating) }),
        mute: () => void settings.patch('highlights', { muted: toggled(settings.v.highlights.muted, !muted) }),
        copyLink: () => void copy(`https://www.twitch.tv/${login}`, 'Link'),
        logs: () => void systemIpc.openLink(`https://logs.cyex.app/?c=${encodeURIComponent(login)}`).catch((err) => toast.error(errorText(err))),
      },
    };
    openMenu(
      e.currentTarget as HTMLElement,
      menuEntries(MORE_DEF, menu, { view: room.view, context: ctx, onaction, values: { chan: login } }),
      'end',
    );
  }

  const STATUS: Partial<Record<ConnStatus, string>> = {
    connecting: 'Connecting…',
    reconnecting: 'Reconnecting…',
    authFailed: 'Twitch didn’t accept this account. Sign in again in Settings → Accounts.',
    unavailable: 'This channel is suspended or doesn’t exist.',
    refused: 'Too many chats joined. Close a few, then open this one again.',
    // V109-F80 Twitch keeps a chat from an account banned there.
    banned: 'You’re banned here, so Twitch keeps this chat from this account.',
    noAnswer: 'Twitch didn’t let this chat in.',
  };
  /** V109-F81 A chat that isn't in offers to try again, never a silent "Not connected yet." */
  const STUCK: ConnStatus[] = ['refused', 'banned', 'noAnswer'];
  let rejoining = $state(false);
  function rejoin() {
    if (!room.view || rejoining) return Promise.resolve();
    rejoining = true;
    return chatIpc
      .rejoin(room.view)
      .catch((err) => toast.error(errorText(err)))
      .finally(() => (rejoining = false));
  }
  // V110-N7 F5 / Ctrl+R rejoin this chat. V111-08 A real one (leave and join, banned or
  // timed out too); Rust says "Chat reloaded." once Twitch answered and fills the gap.
  function reloadChat() {
    const view = room.view;
    if (!view) return;
    void chatIpc.reload(view).catch((err) => toast.error(errorText(err)));
  }
  // svelte-ignore state_referenced_locally
  if (tile) onDestroy(chatReloads.add({ tile, run: reloadChat }));

  // V111-53 A feed tab's "Show in chat" for this tile: once the lines are in, go to the line.
  $effect(() => {
    if (!chatJump.ask || !room.view || !msgs) return;
    const a = untrack(() => chatJump.take(tile));
    if (a) void tick().then(() => requestAnimationFrame(() => msgs?.jumpTo(a.id)));
  });

  /** Hovering the name shows the stream, if the last live check found one (user, 2026/11/01):
   *  a chat-only tile still lights its tab's dot, and this says why. */
  let hoverAt = $state(0);
  const channelTip = $derived.by(() => {
    // By id once the room knows it (a renamed channel keeps its id); by login until then.
    const id = room.state.channelId;
    const stream = (id ? tabs.live[id] : Object.values(tabs.live).find((c) => c.login === login))?.stream;
    const now = hoverAt || Date.now();
    return stream ? liveTip(stream, now) : offlineTip(name ?? login, knownLastStream(login), now);
  });

  const modes = $derived(activeModes(room.state));
  // V112-27 Mods and up change the modes from the chip; everyone else reads it.
  const canModes = $derived(canSetModes(caps));

  /** V112-27 Shows the change at once (like other mod actions); Twitch's ROOMSTATE sets the
   *  real state, and a refusal puts the old one back. */
  function setMode(change: ModeChange) {
    rememberMode(change);
    const before = room.state;
    const shown = withChange(before, change);
    room.state = shown;
    chatIpc.send(room.view, modeCommand(change)).catch((e) => {
      if (room.state === shown) room.state = before;
      toast.error(errorText(e));
    });
  }

  /** V112-30 The length dialog, open over this chat only. */
  let askLength = $state<{ kind: LengthKind; start: string } | null>(null);

  function modesMenu(e: MouseEvent) {
    const ctx = { login, userId: null, display: name ?? login, msgId: null, msg: null, msgTime: null };
    openMenu(
      e.currentTarget as HTMLElement,
      menuEntries(MODES_DEF, { state: room.state, set: setMode, ask: (kind) => {
        closeMenu();
        askLength = { kind, start: lengthStart(kind, lastModes()) };
      } }, { view: room.view, context: ctx, onaction, values: { chan: login } }),
      'start',
    );
  }

  function reply(id: string) {
    replyTo = room.find(id) ?? null;
  }

  /** s3-1 The banner asked twice already. */
  function unpin() {
    chatIpc
      .send(room.view, '/unpin')
      .then(() => toast.success('Unpinned.'))
      .catch((e) => toast.error(errorText(e)));
  }

  /** V107 Deletes the pinned message from chat; Twitch takes the pin down with it. The
   * chat says who it was (V107-P4), so no toast. */
  function deletePinned() {
    const id = room.pinned?.message.id;
    if (!id) return;
    chatIpc.send(room.view, `/delete ${id}`).catch((e) => toast.error(errorText(e)));
  }

  /** V107 Why this account can't delete the pinned message, or null (V107-R14 Rust's
   * answer). Role and age come from the line in chat when it's still here. */
  const deleteWhy = $derived.by(() => {
    const p = room.pinned;
    const s = p?.message.sender;
    if (!p || !s) return 'Twitch didn’t say who sent it.';
    const line = room.find(p.message.id);
    const w = whose({ id: s.id, login: s.login, badges: line?.sender?.badges }, room.account, login);
    return may(caps, 'delete', w, line?.ts ?? null).why;
  });

  // V108-N12 Shared Chat: the header offers "only this channel"
  // while lines from other channels keep coming in. Checked every 30 s, so it lets go when the
  // session ends.
  let clock = $state(Date.now());
  $effect(() => {
    return everyShown(() => (clock = Date.now()), 30_000);
  });
  /** V108-N12 Twitch's own word on the session (signed in with Helix), live; `null` until read. */
  let sharedWith = $state<SharedParticipant[] | null>(null);
  $effect(() => {
    const channel = login;
    let stop: (() => void) | undefined;
    let gone = false;
    void chatxIpc
      .onShared((e) => {
        if (e.channel === channel) sharedWith = e.participants;
      })
      .then((u) => (gone ? u() : (stop = u)));
    chatxIpc
      .sharedState(channel)
      .then((s) => !gone && sharedWith === null && (sharedWith = s.participants))
      .catch(() => {});
    return () => {
      gone = true;
      stop?.();
      sharedWith = null;
    };
  });
  /** The other channels; when Twitch said nothing, lines from them stand in (anonymous chats). */
  // Each channel once: the list comes from Twitch as it is, and a channel named twice broke the
  // keyed list below (the whole tab view with it).
  const partners = $derived((sharedWith ?? []).filter((p, i, all) => p.login !== login && all.findIndex((q) => q.id === p.id) === i));
  const shared = $derived(partners.length > 0 || (!sharedWith?.length && inSharedSession(room.messages, clock)));
  const partnerNames = $derived(listNames(partners.map((p) => whoName(p.login, p.name))));
  const hiddenHere = $derived(room.onlyHere ? hiddenCount(room.messages) : 0);

  function openChannelCard() {
    chatIpc.openUsercard(login, login).catch((e) => toast.error(errorText(e)));
  }
</script>

<!-- Remembers which chat was used last, for chat hotkeys. -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<section
  class="chat"
  style={lookStyle}
  bind:this={el}
  bind:clientWidth={chatW}
  onpointerdown={() => (lastUsed = el ?? null)}
  onfocusin={() => (lastUsed = el ?? null)}
>
  <!-- The header drags a tile in a tiled tab (U3); its buttons stay clickable. -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <header data-tile-head onpointerdown={onheaderdown}>
    <button class="channel" onclick={openChannelCard} onpointerenter={() => {
        hoverAt = Date.now();
        loadLastStream(login);
      }} use:tooltip={channelTip}>{whoName(login, name ?? login)}</button>
    <!-- V110-B3 Outside .modes (which clips): never cut; a dot when the chat is narrow. -->
    {#if recording}
      <span class="mode rec" role="img" aria-label="Recording this chat" use:tooltip={'Recording this chat'}><span class="rec-dot"></span><span class="rec-t">REC</span></span>
    {/if}
    <div class="modes">
      {#if filters.length}<span class="mode" use:tooltip={{ label: 'Shown through filters', hint: 'Change them in ⋯ → Filters.' }}>Filtered</span>{/if}
      {#each modes as m (m.label)}
        {#if canModes}
          <button class="mode room act" aria-haspopup="menu" onclick={modesMenu} use:tooltip={{ label: m.label, hint: m.hint }}>{m.label}</button>
        {:else}
          <span class="mode room" use:tooltip={{ label: m.label, hint: m.hint }}>{m.label}</span>
        {/if}
      {/each}
      <!-- A narrow chat: one short chip, the full list in its tooltip. -->
      {#if modes.length}
        {#if canModes}
          <button class="mode compact act" aria-haspopup="menu" aria-label="Chat modes" onclick={modesMenu} use:tooltip={{ label: modes.map((m) => m.label).join(' · '), hint: 'Change chat modes' }}>
            <Icon name="lock" size={11} />{modes.length > 1 ? modes.length : ''}
          </button>
        {:else}
          <span class="mode compact" use:tooltip={{ label: modes.map((m) => m.label).join(' · '), hint: 'Chat modes' }}>
            <Icon name="lock" size={11} />{modes.length > 1 ? modes.length : ''}
          </span>
        {/if}
      {:else if canModes}
        <!-- V112-27 Nothing on: a quiet way in for mods. -->
        <button class="mode quiet act" aria-haspopup="menu" aria-label="Chat modes" onclick={modesMenu} use:tooltip={{ label: 'Chat modes', hint: 'Slow, followers-only, subscribers-only and more.' }}>
          <Icon name="sliders" size={11} /><span class="q-t">Modes</span>
        </button>
      {/if}
    </div>
    {#if settings.v.chat.rateMeter}<RateMeter {login} />{/if}
    {#if partners.length}
      <!-- V108-N12 Who's in the shared chat, as Twitch says it; follows joins and leaves. -->
      <span class="partners" use:tooltip={{ label: `Shared chat with ${partnerNames}` }}>
        {#each partners.slice(0, 3) as p (p.id)}
          {@const r = catalogs.room(p.id)}
          {#if r?.avatar}<img src={r.avatar} alt="" />{:else}<span class="blank"></span>{/if}
        {/each}
        {#if partners.length > 3}<span class="more">+{partners.length - 3}</span>{/if}
      </span>
    {/if}
    {#if shared || room.onlyHere}
      <!-- V108-N12 Shared Chat. -->
      <IconButton
        icon="layers"
        label={room.onlyHere ? 'Showing only this channel' : 'Only this channel'}
        hint={room.onlyHere
          ? `${hiddenHere ? `${formatNumber(hiddenHere)} hidden. ` : ''}Click to show every channel again.`
          : 'Hide lines from the other channels in this shared chat.'}
        size={15}
        active={room.onlyHere}
        toggle
        onclick={() => (room.onlyHere = !room.onlyHere)}
      />
    {/if}
    {#if modRole}
      <!-- V101-33 Mod mode: delete, timeout and ban in front of each line, per chat. -->
      <IconButton
        icon="sword"
        label={modMode ? 'Mod mode on' : 'Mod mode'}
        hint="Delete, timeout and ban buttons in front of each message."
        size={15}
        active={modMode}
        toggle
        onclick={() => mods.setModMode(login, !modMode)}
      />
      {#if onmodview}
        <IconButton
          icon="shield"
          label={modviewOpen ? 'Close mod view' : 'Mod view'}
          hint="Mod tools for this chat."
          size={15}
          active={modviewOpen}
          toggle
          onclick={onmodview}
        />
      {/if}
    {/if}
    {#if chart}
      <div class="chartwrap">
        <IconButton
          icon="activity"
          label="Viewers over time"
          size={15}
          active={chartOpen}
          toggle
          onclick={() => (chartOpen = !chartOpen)}
        />
        <Popover bind:open={chartOpen} align="end" label="Viewers over time"><ViewerChart channelId={chart} /></Popover>
      </div>
    {/if}
    {#if !tight}
      <IconButton
        icon="users"
        label="Viewers"
        hint="Who’s in this chat."
        size={15}
        active={viewers}
        toggle
        onclick={() => (viewers = !viewers)}
      />
    {/if}
    {@render actions?.()}
    <IconButton
      icon="more"
      label="More"
      hint="Search, translate, record, filters and more."
      size={15}
      onclick={more}
    />
  </header>
  {#if room.error}
    <p class="status bad">{room.error}</p>
  {:else if STATUS[room.status]}
    <!-- V110-M28 Banned, the chat still reads: the app listens without the account. -->
    {@const reading = room.status === 'banned' && settings.v.chat.readWhileBanned}
    <p class="status" class:bad={!reading && ['authFailed', 'unavailable', ...STUCK].includes(room.status)}>
      <span>{reading ? 'Reading anonymously while you’re banned.' : STATUS[room.status]}</span>
      {#if STUCK.includes(room.status)}<Button variant="link" small disabled={rejoining} onclick={rejoin}>Reconnect</Button>{/if}
    </p>
  {/if}
  <!-- V102-24 A short chat keeps its messages and message box: these scroll instead. -->
  <div class="banners">
    <HypeTrain {login} channelId={room.state.channelId} account={room.account} onclosed={() => input?.focus()} />
    <EventsButton channel={login} pin={room.pinned} pinKnown={room.pinKnown} />
    <!-- V110-U43 -->
    <RaidBanner channel={login} channelId={room.state.channelId} account={room.account} />
    {#if room.pinned}
      <PinnedBanner
        pin={room.pinned}
        channel={login}
        account={room.account}
        onunpin={modRole && !room.pinned.paid ? unpin : undefined}
        ondelete={modRole && !room.pinned.paid ? deletePinned : undefined}
        {deleteWhy}
        raiding={!!raids.of(room.state.channelId)}
      />
    {/if}
    <VotesBanner channel={login} view={() => room.view} signedIn={room.account !== null} account={room.account} />
    <LiveChatBar channel={login} />
    <!-- V113-15 -->
    {#if tile}<TogetherBar {tile} {login} />{/if}
  </div>
  <div class="body">
    <MessageList
      bind:this={msgs}
      {room}
      {readKey}
      canReply={room.account !== null}
      canSend={() => input?.canSend() ?? false}
      onreply={reply}
      {onlink}
      onmention={(l) => input?.mention(l)}
      onprefill={(t) => input?.prefill(t)}
      oninsert={(t) => input?.insertText(t)}
      {onaction}
      onleave={() => input?.focus()}
      inputText={() => input?.currentText() ?? ''}
    />
    <!-- V108-C35 Over the bottom of the messages, above the message box. -->
    <HypeUnlock account={room.account} channelId={room.state.channelId} oninsert={(t) => input?.insertText(t)} onclosed={() => input?.focus()} />
    <!-- V101-35 Over the messages, so the list keeps its place underneath. -->
    {#if viewers}
      <div class="viewers"><ViewerList
          account={room.account}
          {login}
          view={room.view}
          onclose={() => (viewers = false)}
          onmention={(l) => input?.mention(l)}
          onprefill={(t) => input?.prefill(t)}
          {onaction}
        /></div>
    {/if}
    {#if cosmeticsOpen && account}<CosmeticsPopup {account} onclose={closeCosmetics} />{/if}
  </div>
  <ResubBanner {account} {login} bind:share={sendOverride} bind:active={resubUp} />
  {#if room.account !== null && accounts.can('sendChat', room.account)}
    <StreakShare account={room.account} login={room.login} channelId={room.state.channelId} held={resubUp} />
  {/if}
  <ChatInput bind:this={input} {room} bind:replyTo {onsignin} {onaction} override={sendOverride} />
  {#if askLength}
    <ModeLengthDialog
      kind={askLength.kind}
      start={askLength.start}
      onok={(c) => {
        askLength = null;
        setMode(c);
      }}
      oncancel={() => (askLength = null)}
    />
  {/if}
  {#if subscribing && account}<SubDialog {account} {login} onclose={() => (subscribing = false)} />{/if}
</section>

<style>
  .chat {
    container: chat / inline-size;
    position: relative;
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--page);
  }
  .chartwrap {
    position: relative;
    display: flex;
  }
  header {
    display: flex;
    align-items: center;
    gap: 4px;
    height: 36px;
    padding: 0 6px 0 8px;
    border-bottom: 1px solid var(--border);
  }
  /* V109-F85 The name wins: the chips collapse to one icon chip (container query below) and
     clip before the name is cut; only a very long name still gives way (…). */
  .channel {
    flex: 0 1 auto;
    max-width: 55%;
    min-width: 3ch;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    padding: 2px 4px;
    background: none;
    border: 0;
    border-radius: var(--r-inner-3);
    font-weight: 700;
  }
  .channel:hover {
    background: var(--surface-hover);
  }
  .modes {
    flex: 1 1 0;
    display: flex;
    gap: 4px;
    min-width: 0;
    overflow: hidden;
  }
  /* V108-N12 Overlapping pictures of the other channels, like Twitch's own header. */
  .partners {
    display: inline-flex;
    align-items: center;
    flex: none;
    padding-left: 4px;
  }
  .partners img,
  .partners .blank {
    width: 16px;
    height: 16px;
    margin-left: -4px;
    border-radius: 50%;
    border: 1px solid var(--page);
    background: var(--surface);
    object-fit: cover;
  }
  .partners .more {
    margin-left: 3px;
    color: var(--muted);
    font-size: var(--text-hint);
    font-variant-numeric: tabular-nums;
  }
  .mode {
    padding: 1px 6px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--r-control);
    color: var(--muted);
    font-size: 0.72rem;
    font-weight: 600;
    white-space: nowrap;
    flex: none;
  }
  .mode.compact {
    display: none;
  }
  /* V112-27 A mod's chip is a button: same look, hover and a focus ring. */
  button.mode {
    font-family: inherit;
    cursor: pointer;
  }
  button.mode.act:hover {
    background: var(--surface-hover);
    color: var(--text);
  }
  button.mode.act:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: -2px;
  }
  .mode.quiet {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    background: none;
    border-color: transparent;
    color: var(--dim);
  }
  /* V117-30 Every button in the row is 28 px, as the account and Follow buttons. */
  header :global(.icon-btn) {
    width: 28px;
    height: 28px;
  }
  /* V108-F60n Narrow: the buttons slim down and the chips give way before the name does. */
  @container chat (max-width: 280px) {
    header :global(.icon-btn) {
      width: 24px;
    }
    .modes {
      flex: 0 1 auto;
    }
  }
  @container chat (max-width: 400px) {
    .mode.room {
      display: none;
    }
    .mode.compact {
      display: inline-flex;
      align-items: center;
      gap: 3px;
    }
    .q-t {
      display: none;
    }
  }
  .mode.rec {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--red);
    border-color: var(--red);
  }
  .rec-dot {
    display: none;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--red);
  }
  /* V110-B3 The name gives way first; the chip is a dot from here down. */
  @container chat (max-width: 360px) {
    .mode.rec {
      padding: 4px;
    }
    .rec-t {
      display: none;
    }
    .rec-dot {
      display: block;
    }
  }
  .banners {
    flex: none;
    max-height: 40%;
    overflow-y: auto;
  }
  .body {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
  }
  /* The message box always shows. */
  .chat > :global(.input) {
    flex: none;
  }
  .viewers {
    position: absolute;
    inset: 0;
    z-index: var(--z-panel);
    display: flex;
    background: var(--page);
  }
  .status {
    margin: 0;
    padding: 6px 10px;
    border-bottom: 1px solid var(--border);
    color: var(--muted);
    font-size: 0.8rem;
  }
  .status.bad {
    color: var(--yellow);
  }
  .status {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 2px 8px;
  }
</style>
