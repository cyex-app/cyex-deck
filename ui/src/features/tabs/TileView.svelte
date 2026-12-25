<!-- One channel in a tab (U3): stream, chat or both, split by a draggable divider (3.11)
     on the side set in Settings (2.1). A clip or VOD linked in a chat-only tile opens
     beside the chat (1.19, P7); while a VOD plays here the chat can replay it (P8). The
     chat can pop out on its own (1.58). In tiled tabs the header drags the tile. Too small
     for both, the panels turn round until there's room again (V102-24). The shield opens
     the channel's mod view next to the stream, the chat stepping aside or the view popping
     out when there's no room (V102-26, `fitModview`). V103-05 The panels are one panel
     layout (`PanelLayout`): in an unlocked tab any of them (stream, chat, mod view) drags
     onto a side of another, and an arrangement made by hand is kept with the tile. The
     stream never moves in the page, so it never restarts. V103-07 The mod view's stream
     panel shows this tile's player in its place. -->
<script lang="ts">
  import { getContext, untrack } from 'svelte';

  import { popOut } from '../../app/panels';
  import IconButton from '../../components/IconButton.svelte';
  import type { PanelCtl } from '../../components/panel';
  import PanelLayout from '../../components/PanelLayout.svelte';
  import type { Tab } from '../../ipc/bindings/Tab';
  import type { Tile } from '../../ipc/bindings/Tile';
  import { type Box, fitModview, fitShared, fitTile, type ModFit, MODVIEW, MODVIEW_SHARE, STREAM, type TileFit } from '../../lib/fit';
  import {
    type Edge,
    ensure,
    type Fitted,
    fitTree,
    has,
    isSplit,
    leaves,
    MARGIN,
    matchSplit,
    move,
    type Node,
    nodeAt,
    prune,
    type Rect,
    setSizes,
    setSizesByKey,
    splitKey,
  } from '../../lib/panels';
  import StreamSide from '../channel/StreamSide.svelte';
  import ChatView from '../chat/ChatView.svelte';
  import { chatPlace } from '../chat/chatPlace';
  import { setChatAsleep, setChatKept } from '../chat/chatKept';
  import FeedView from '../chat/FeedView.svelte';
  import KindFeed from '../feeds/KindFeed.svelte';
  import ReplayChat from '../chat/ReplayChat.svelte';
  import ClipPlayer from '../player/ClipPlayer.svelte';
  import { openTarget, tileState } from '../player/players.svelte';
  import VodPlayer from '../player/VodPlayer.svelte';
  import { mods } from '../modview/moderation.svelte';
  import ModViewPanel from '../modview/ModViewPanel.svelte';
  import { modviewPlace, modviewRoute } from '../modview/where.svelte';
  import { claimsOnClick, isControl } from './audioFocus';
  import { takeSound } from './takeSound';
  import { drag } from './drag.svelte';
  import { chatHiddenIn } from './theatre';
  import { together } from './together.svelte';
  import { theatre } from './theatre.svelte';
  import { aboveChat, BAR_SLOT, type BarSlots } from './aboveChat.svelte';
  import { chatSide, layout } from './layout.svelte';
  import { tileCtx } from './menus';
  import TileActions from './TileActions.svelte';
  import { chatRoute, DEFAULT_RATIO, tabs, tiles } from './tabs.svelte';
  import { chatSideIn, chatSideOf, shareOf, TILE_PANELS, tileMin, tileTree, turnedShares } from './tileLayout';
  import { whoName } from '../../lib/who.svelte';

  interface Props {
    tile: Tile;
    tab: Tab;
    popout: boolean;
    onsignin: () => void;
    /** V102-15 Kept playing out of sight. */
    background?: boolean;
    /** V114-M52 Kept out of sight with nothing playing: the stream panel stays empty meanwhile. */
    asleep?: boolean;
  }

  let { tile, tab, popout, onsignin, background = false, asleep = false }: Props = $props();
  /** Its tab is out of sight. */
  const away = $derived(background || asleep);

  const tiled = $derived(tiles(tab).length > 1);
  const feedTitle = $derived(tiles(tab).length === 1 && tab.alias ? tab.alias : (tile.feed ?? ''));
  const shared = $derived(tileState(tile.id));
  const chatPopped = $derived(tabs.chats.has(tile.id));
  /** The chat shows here unless the mod view needs its room (V102-26). */
  // V110-B10 The player's Hide chat button folds it away for the length of theatre.
  // V114-M52 Out of sight a chat stays as it was, so showing the tab again builds nothing; a feed or a
  // chat replaying a VOD still folds away while its tab plays out of sight (such tabs never sleep).
  const chatWanted = $derived(
    tile.show.chat &&
      !chatPopped &&
      !(background && (tile.feed || (shared.replay && shared.vod))) &&
      !chatHiddenIn(theatre.tile, tile.id, theatre.chatHidden),
  );
  /** 1.19, P7 Only beside a chat-only tile. */
  const side = $derived(tile.show.player ? null : shared.side);
  const replay = $derived(shared.replay ? shared.vod : null);

  // V102-26 The channel's mod view in this tile, for an account that mods it (V102-21).
  const canMod = $derived(!tile.feed && mods.moderating(tile.channel.login) !== null);
  const modOpen = $derived(modviewPlace.isOpen(tile.id));
  const modWanted = $derived(canMod && modviewPlace.isIn(tile.id) && !away);

  // V103-07 The mod view's stream panel asks for this tile's player.
  const slot = $derived(tile.show.player && modWanted ? (layout.slots.get(tile.id) ?? null) : null);
  /** The stream (or a clip beside the chat) has its own place in the tile. */
  const streamIn = $derived((tile.show.player || side !== null) && !slot);
  /** The chat shares the tile with the stream, a clip or the mod view. */
  const paired = $derived(chatWanted && (streamIn || modWanted));

  /** V103-05 Arranged by hand, else from the chat's side and the mod view's fit. */
  const custom = $derived(tile.layout ?? null);

  let box = $state<Box>({ w: 0, h: 0 });
  let inner = $state<HTMLElement>();

  // V102-24 Measured, then fitted: the user's side (V102-23, else Settings 2.1), the chat
  // widened or turned round when it would be too small. Held while something's dragged.
  let fit = $state<TileFit | null>(null);
  /** A divider dragged while the panels are turned round: kept until they turn back. */
  let movedRatio = $state<number | null>(null);

  $effect(() => {
    if (drag.item || custom) return;
    const b = box;
    if (!paired) {
      fit = null;
      return;
    }
    // Out of sight (a tab kept playing) nothing changes.
    if (b.w <= 0 || b.h <= 0) return;
    // Beside a chat with no stream the mod view needs its own room (V102-26).
    // V118-99 Several channels in the tab and no side picked for this one: where the stream is bigger.
    const shared = streamIn && !modWanted && tile.chatSide == null && tiles(tab).length > 1;
    const was = untrack(() => fit?.moved ?? false);
    const next = shared ? fitShared(b, chatSide(tile), tile.ratio, was) : fitTile(b, chatSide(tile), tile.ratio, was, streamIn ? STREAM : MODVIEW);
    if (!next.moved) movedRatio = null;
    fit = next;
  });

  const shownSide = $derived(fit?.side ?? chatSide(tile));

  // V110-U52 "Above chat": the tab bar over this tile's chat. Only for the one tile of a tab
  // with the chat beside the stream as the user set it: the chat turned under the stream to
  // fit, a mod view, or a hand-made arrangement send the bar back to the top.
  // V110-U54 The tile only keeps a slot at the top of its chat column; the window's one bar
  // (`AboveBar`) moves into it. Pop-outs have no `BAR_SLOT`.
  const barSlots = getContext<BarSlots | undefined>(BAR_SLOT);
  const barAway = $derived(!!fit?.moved || modWanted || custom !== null);
  $effect(() => {
    if (away || popout) return;
    const off = barAway;
    untrack(() => aboveChat.mark(tab.id, off));
  });
  const barSlot = $derived(!!barSlots && !popout && aboveChat.applies(tab));
  const ratio = $derived(fit?.moved ? (movedRatio ?? fit.ratio) : (fit?.ratio ?? tile.ratio));

  // V102-26 Where the mod view goes in the stream's area, next to the chat as fitted above.
  let modFit = $state<ModFit | null>(null);
  $effect(() => {
    if (drag.item || custom) return;
    const b = box;
    if (!modWanted) {
      modFit = null;
      return;
    }
    if (b.w <= 0 || b.h <= 0) return;
    const chat = chatWanted ? { side: shownSide, ratio } : null;
    const partner = streamIn ? (tile.show.player ? 'stream' : 'clip') : null;
    const share = tile.modviewShare ?? MODVIEW_SHARE;
    modFit = fitModview({ tile: b, chat, partner, share }, untrack(() => modFit));
  });

  /** Every panel this tile has with its arrangement made by hand, in the default slots
   * for those it didn't have then. */
  function wantedIds(): string[] {
    return TILE_PANELS.filter((id) => (id === 'stream' ? streamIn : id === 'chat' ? chatWanted : modWanted));
  }

  function fullTree(b: Box): Node {
    const wide = b.w - (b.h * 16) / 9 > 0;
    return tileTree({
      stream: true,
      chat: true,
      modview: true,
      side: chatSide(tile),
      ratio: tile.ratio,
      modRow: wide,
      modShare: tile.modviewShare ?? MODVIEW_SHARE,
    })!;
  }

  // V103-05 The same rules for an arrangement made by hand: shares keep the panels' least
  // sizes, a two-panel split turns round; then the chat steps aside for the mod view, then
  // the mod view goes out into its own window. Showing the chat again takes `MARGIN` more.
  let own = $state<{ base: Node | null; fitted: Fitted | null; hideChat: boolean; out: boolean } | null>(null);
  $effect(() => {
    if (drag.item) return;
    if (!custom) {
      own = null;
      return;
    }
    const b = box;
    if (b.w <= 0 || b.h <= 0) return;
    const want = wantedIds();
    const base = ensure(
      prune(custom, (id) => want.includes(id)),
      want.filter((id) => !has(custom, id)),
      fullTree(b),
    );
    const last = untrack(() => own);
    if (!base) {
      own = { base, fitted: null, hideChat: false, out: false };
      return;
    }
    const opts = { min: tileMin, turn: true, turned: last?.fitted?.turned, turnedSizes: turnedShares };
    let f = fitTree(base, b, opts);
    let hideChat = false;
    let out = false;
    if (modWanted && has(base, 'chat')) {
      const room = last?.hideChat ? fitTree(base, { w: b.w - MARGIN, h: b.h - MARGIN }, opts).fits : f.fits;
      if (!room) {
        hideChat = true;
        f = fitTree(prune(base, (id) => id !== 'chat')!, b, opts);
      }
    }
    if (modWanted && !f.fits) {
      // No room even so: it pops out, and the tile gets its stream and chat back.
      out = true;
      hideChat = false;
      const rest = prune(base, (id) => id !== 'modview');
      f = rest ? fitTree(rest, b, opts) : f;
    }
    own = { base, fitted: f, hideChat, out };
  });

  const modReady = $derived(custom ? own !== null : modFit !== null);
  const modOut = $derived(custom ? (own?.out ?? false) : (modFit?.out ?? false));
  const hideChat = $derived(custom ? (own?.hideChat ?? false) : (modFit?.hideChat ?? false));
  const modShown = $derived(modWanted && modReady && !modOut);
  const showChat = $derived(chatWanted && !(modWanted && hideChat));
  /** V113-35 Folded away, the chat stays loaded out of sight: joined, lines coming in, back at once. */
  const chatKept = $derived(
    chatPlace({
      shown: showChat,
      feed: !!tile.feed,
      player: tile.show.player,
      chat: tile.show.chat,
      folded: !!tile.chatFolded,
      popped: chatPopped,
      background,
    }) === 'kept',
  );
  setChatKept(() => chatKept);
  setChatAsleep(() => away);

  /** A moment with no room before it pops out: not while a window is dragged smaller past it. */
  const OUT_AFTER_MS = 400;
  $effect(() => {
    const id = tile.id;
    if (!modWanted || !modReady) return;
    if (!modOut) {
      untrack(() => modviewPlace.fitted(id, false));
      return;
    }
    const t = setTimeout(() => modviewPlace.fitted(id, true), OUT_AFTER_MS);
    return () => clearTimeout(t);
  });

  const modRow = $derived(modFit?.row ?? true);
  const modShare = $derived(modFit?.share ?? MODVIEW_SHARE);

  /** V103-05 A divider dragged on a hand-made arrangement turned round to fit: kept until
   * it turns back. */
  let temp = $state<{ key: string; sizes: number[] } | null>(null);
  $effect(() => {
    if (!own?.fitted?.turned.size) temp = null;
  });

  /** What's laid out: the default fitted as before, or the hand-made one fitted. */
  const shown = $derived.by<Node | null>(() => {
    if (!custom) {
      return tileTree({ stream: streamIn, chat: showChat, modview: modShown, side: shownSide, ratio, modRow, modShare });
    }
    const t = own?.fitted?.tree ?? null;
    return t && temp ? setSizesByKey(t, temp.key, temp.sizes) : t;
  });
  const scroll = $derived(custom && own?.fitted && !own.fitted.fits ? own.fitted.box : null);
  /** V113-35 Where the kept chat waits: the place it shows in again, so nothing inside it moves then. */
  const keptTree = $derived(
    chatKept ? tileTree({ stream: streamIn, chat: true, modview: modShown, side: shownSide, ratio, modRow, modShare }) : null,
  );

  /** V117-22 The chat's side of the stream as laid out (a hand-made layout too), so the player's
   * Hide chat button sits on that edge; while the chat is away, where it comes back. */
  const chatAt = $derived(chatSideIn(shown) ?? chatSideIn(keptTree) ?? (custom ? chatSideIn(own?.base ?? null) : null) ?? shownSide);

  // V103-07 This tile's player over the mod view's stream panel, following it around.
  let hostRect = $state<Rect | null>(null);
  $effect(() => {
    const el = slot;
    const base = inner;
    if (!el || !base) {
      hostRect = null;
      return;
    }
    void layout.moved;
    const measure = () => {
      const a = el.getBoundingClientRect();
      const b = base.getBoundingClientRect();
      hostRect = { x: a.left - b.left, y: a.top - b.top, w: a.width, h: a.height };
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    ro.observe(base);
    return () => ro.disconnect();
  });
  const hosted = $derived<Record<string, Rect | null>>(slot ? { stream: hostRect } : {});

  /** Kept with the tile; the default half is saved as none, so "Reset layout" has nothing to undo. */
  function setModShare(share: number): Promise<unknown> {
    // V110-F07 Only the half itself: a dragged share near it is kept as dragged, or it jumped on release.
    return tabs.apply({ op: 'modviewShare', tile: tile.id, share: Math.abs(share - MODVIEW_SHARE) < 1e-6 ? null : share });
  }

  /** `share` is the chat's. Turned round, the divider only moves it for now. */
  function setRatio(share: number): Promise<unknown> | undefined {
    if (!fit?.moved) return tabs.apply({ op: 'ratio', tile: tile.id, ratio: share });
    movedRatio = share;
  }

  /** V110-F07 Returns the save, so the layout keeps the dragged sizes until it's back. */
  function resized(path: number[], sizes: number[]): Promise<unknown> | undefined {
    const s = shown ? nodeAt(shown, path) : null;
    if (!s || !isSplit(s)) return;
    if (!custom) {
      const which = shareOf(s);
      if (which?.kind === 'chat') return setRatio(sizes[which.index]);
      if (which?.kind === 'modview') return setModShare(sizes[which.index]);
      return;
    }
    const at = matchSplit(custom, shown!, path);
    if (at) return tabs.apply({ op: 'layout', tile: tile.id, layout: setSizes(custom, at, sizes) });
    temp = { key: splitKey(s), sizes };
  }

  /** V101-14 A double-click on a divider puts it back. */
  function resetSplit(path: number[]) {
    const s = shown ? nodeAt(shown, path) : null;
    if (!s || !isSplit(s)) return;
    if (!custom) {
      const which = shareOf(s);
      // Turned round to fit, the chat goes back to its fitted share, not 28 % of the height.
      if (which?.kind === 'chat' && fit?.moved) movedRatio = null;
      else if (which?.kind === 'chat') void setRatio(DEFAULT_RATIO);
      else if (which?.kind === 'modview') void setModShare(MODVIEW_SHARE);
      return;
    }
    void resized(path, s.parts.map(() => 1 / s.parts.length));
  }

  /** V103-05 A panel dropped on a side of another. Just a stream and a chat is kept as the
   * chat's side (V102-23); anything else as an arrangement of the tile. */
  function dropped(panel: string, target: string | null, edge: Edge) {
    const base = custom
      ? (own?.base ?? custom)
      : tileTree({
          stream: streamIn,
          chat: showChat,
          modview: modShown,
          side: chatSide(tile),
          ratio: tile.ratio,
          modRow,
          modShare: tile.modviewShare ?? MODVIEW_SHARE,
        });
    const next = move(base, panel, target, edge);
    if (!next) return;
    const chat = custom ? null : chatSideOf(next);
    if (chat) void tabs.apply({ op: 'chatSide', tile: tile.id, side: chat });
    else void tabs.apply({ op: 'layout', tile: tile.id, layout: next });
  }

  function toggleMod() {
    modviewPlace.toggleIn(tile.id, tile.channel.login);
  }

  const unlocked = $derived(layout.isUnlocked(tab.id));
  const count = $derived(leaves(shown).length);
  const tileGrab = $derived(tiled ? (e: PointerEvent) => drag.begin(e, { kind: 'tile', id: tile.id }, whoName(tile.channel.login, tile.channel.name)) : undefined);

  /** In an unlocked tab a panel drags to a side of another (V103-05); in a tiled tab the
   * header drags the tile (U3). */
  function grabOf(ctl: PanelCtl) {
    return ctl.grab && count > 1 ? ctl.grab : tileGrab;
  }

  /** Drop zone shown while something that can land here is dragged over. */
  const zone = $derived.by(() => {
    const item = drag.item;
    const t = drag.target;
    if (!item || t?.kind !== 'tile' || t.id !== tile.id) return null;
    if (item.kind === 'tile') return item.id === tile.id ? null : t.zone;
    if (item.kind === 'panel') return item.tile && item.tile !== tile.id ? t.zone : null;
    const from = tabs.tab(item.id);
    return from && from.id !== tab.id && tiles(from).length === 1 ? t.zone : null;
  });

  /** 1.58 */
  function popChat() {
    void popOut(chatRoute(tile.id), `${whoName(tile.channel.login, tile.channel.name)} chat`);
  }

  /** V108-N13 A click on a stream tile moves the sound to it. After the tile's own buttons ran,
   * so its volume button still reads the state it was clicked in. Not from a text box. */
  function pick(e: MouseEvent) {
    if (!tiled || !tile.show.player || tile.feed || !claimsOnClick(e.target as Element | null)) return;
    takeSound(tab, tile, isControl(e.target as Element | null));
  }

  const names: Record<string, string> = { stream: 'stream', chat: 'chat', modview: 'mod view' };
</script>

{#snippet actions()}
  {#if canMod && !showChat}
    <!-- V102-26 Where no chat carries the shield. -->
    <IconButton
      icon="shield"
      label={modOpen ? 'Close mod view' : 'Mod view'}
      hint="Mod tools for this channel."
      size={15}
      active={modOpen}
      toggle
      onclick={toggleMod}
    />
  {/if}
  {#if shared.vod && !shared.replay}
    <button class="replay-btn" onclick={() => (shared.replay = true)}>Chat replay</button>
  {/if}
  <TileActions {tile} {tab} {tiled} {popout} />
{/snippet}

<!-- V101-21 A live chat's ⋯ holds the tile's entries too. -->
{#snippet chatActions()}
  {#if shared.vod && !shared.replay}
    <button class="replay-btn" onclick={() => (shared.replay = true)}>Chat replay</button>
  {/if}
  <TileActions {tile} {tab} {tiled} {popout} menu={false} onpopchat={tile.show.player && !chatPopped ? popChat : undefined} />
{/snippet}

{#snippet chat(onheaderdown: ((e: PointerEvent) => void) | undefined)}
  {#if tile.feed && tile.feedKind !== 'rules'}
    <KindFeed kind={tile.feedKind} name={feedTitle} {actions} {onheaderdown} />
  {:else if tile.feed}
    <FeedView name={tile.feed} title={feedTitle} {actions} {onheaderdown} />
  {:else if replay}
    <ReplayChat
      videoId={replay.id}
      time={replay.time}
      login={tile.channel.login}
      name={tile.channel.name}
      onlive={() => (shared.replay = false)}
      {actions}
      {onheaderdown}
      paused={chatKept}
    />
  {:else}
    {#key `${tile.channel.login}/${tile.account}/${tile.filters.join()}`}
      <ChatView
        login={tile.channel.login}
        name={tile.channel.name}
        account={tile.account}
        readKey={tile.id}
        tile={tile.id}
        actions={chatActions}
        tileMenu={() => tileCtx(tab, tiled ? tile : null)}
        {onheaderdown}
        {onsignin}
        onlink={(t) => openTarget(tile, t)}
        filters={tile.filters}
        look={tab.look}
        onfilters={(filters) => void tabs.apply({ op: 'filters', tile: tile.id, filters })}
        onpopout={tile.show.player && !popout ? popChat : undefined}
        onoverlay={() => void popOut(`overlay/${tile.id}`)}
        onmodview={toggleMod}
        modviewOpen={modOpen}
        chart={!tile.show.player && tabs.live[tile.channel.id]?.stream ? tile.channel.id : undefined}
      />
    {/key}
  {/if}
{/snippet}

{#snippet beside()}
  <div class="beside">
    {#if side?.kind === 'clip'}
      {#key side.slug}<ClipPlayer slug={side.slug} {tile} onclose={() => (shared.side = null)} />{/key}
    {:else if side?.kind === 'video'}
      {#key side.id}<VodPlayer id={side.id} at={side.at} {tile} account={tile.account} {shared} onclose={() => (shared.side = null)} />{/key}
    {/if}
  </div>
{/snippet}

{#snippet panel(id: string, ctl: PanelCtl)}
  {#if id === 'stream'}
    {#if asleep}
      <!-- V114-M52 Nothing plays, loads or decodes asleep; the stream comes back as on a fresh switch. -->
      <div class="beside"></div>
    {:else if tile.show.player}
      <StreamSide
        {tile}
        actions={showChat ? undefined : actions}
        onheaderdown={grabOf(ctl)}
        onpopchat={tile.show.chat && !chatPopped && !popout ? popChat : undefined}
        onbringchat={chatPopped ? () => tabs.dockChat(tile.id) : undefined}
        bare={slot !== null}
        {popout}
        {chatAt}
      />
    {:else}
      {@render beside()}
    {/if}
  {:else if id === 'chat'}
    <!-- V110-U52 Always the same wrapper, so the chat isn't rebuilt when the bar comes or goes. -->
    <div class="chat-col" data-chat-col>
      {#if barSlot && barSlots && !chatKept}
        <div class="above-slot" style:min-height="{barSlots.height}px" {@attach barSlots.slot(tab.id)}></div>
      {/if}
      <div class="chat-body">{@render chat(grabOf(ctl))}</div>
    </div>
  {:else if id === 'modview'}
    <ModViewPanel
      route={modviewRoute(tile.channel.login)}
      onpopout={() => modviewPlace.popOut(tile.id)}
      onclose={() => modviewPlace.close(tile.id)}
      host={tile.show.player ? tile.id : null}
      ongrab={ctl.grab && count > 1 ? ctl.grab : undefined}
      chatNear={showChat || (tile.show.chat && chatPopped)}
    />
  {/if}
{/snippet}

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="tile" data-tile-id={tile.id} onclick={pick}>
  <PanelLayout
    key="tile-{tile.id}"
    {shown}
    size={scroll}
    order={TILE_PANELS}
    {panel}
    {unlocked}
    bind:box
    bind:inner
    min={tileMin}
    tile={tile.id}
    label={(id) => `${whoName(tile.channel.login, tile.channel.name)} ${names[id] ?? id}`}
    {hosted}
    kept={keptTree}
    onresize={resized}
    onreset={(path) => resetSplit(path)}
    ondrop={dropped}
  />
  {#if !shown && !slot && !away && chatPopped}
    <div class="popped">
      Chat is in its own window.
      <button onclick={() => tabs.dockChat(tile.id)}>Bring it back</button>
    </div>
  {/if}
  {#if together.notes[tile.id]}
    <!-- V113-15 A Stream Together partner left or the session ended: said, never closed. -->
    <div class="together-note" role="status">
      <span>{together.notes[tile.id]}</span>
      <IconButton icon="x" label="Got it" size={13} onclick={() => together.forgetNote(tile.id)} />
    </div>
  {/if}
  {#if zone}<div class="drop {zone}"></div>{/if}
</div>

<style>
  .together-note {
    position: absolute;
    /* Under the stream's 36 px header, never over its buttons. */
    top: 44px;
    left: 50%;
    z-index: 2;
    display: flex;
    align-items: center;
    gap: 4px;
    max-width: calc(100% - 16px);
    padding: 2px 2px 2px 10px;
    transform: translateX(-50%);
    background: var(--elevated);
    border: 1px solid var(--border-strong);
    border-radius: var(--r-surface);
    box-shadow: var(--shadow-pop);
    color: var(--text);
    font-size: 0.78rem;
    white-space: nowrap;
  }
  .together-note span {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .tile {
    position: relative;
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
  }
  .chat-col {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .chat-body {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
  }
  /* V110-U54 Room for the bar at the top of the chat column (`AboveBar` moves in here). */
  .above-slot {
    display: flex;
    flex-direction: column;
    flex: none;
    min-width: 0;
  }
  .beside {
    position: relative;
    flex: 1;
    min-width: 0;
    display: flex;
    background: #000;
  }
  .popped {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    color: var(--muted);
    font-size: 0.8rem;
  }
  .popped button,
  /* V117-30 28 px, as every button in the chat header row (the account and Follow buttons). */
  .replay-btn {
    flex: none;
    display: inline-flex;
    align-items: center;
    height: 28px;
    padding: 0 10px;
    background: var(--accent-dim);
    border: 0;
    border-radius: var(--r-control);
    color: var(--accent-text);
    font-size: 0.75rem;
    font-weight: 600;
    white-space: nowrap;
  }
  .drop {
    position: absolute;
    z-index: var(--z-panel);
    background: var(--accent-wash);
    border: 2px solid var(--accent-border);
    border-radius: var(--r-control);
    pointer-events: none;
  }
  .center {
    inset: 20%;
  }
  .left {
    inset: 0 50% 0 0;
  }
  .right {
    inset: 0 0 0 50%;
  }
  .top {
    inset: 0 0 50% 0;
  }
  .bottom {
    inset: 50% 0 0 0;
  }
</style>
