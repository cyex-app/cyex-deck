<!-- A tab's content (U3): columns of tiles with draggable dividers. Sizes are shares,
     so the layout follows the window (3.10). Columns too narrow for their chats stack
     into one until there's room again (V102-24). Unlocked, a bar says how to move the
     panels (V102-23, V103-05). F13 Every tile is absolutely placed from one list in a
     fixed order (by id), like panels since V103-05: moving a tile changes only its box, so
     no stream in the tab restarts. -->
<script lang="ts">
  import { onDestroy, untrack } from 'svelte';

  import Button from '../../components/Button.svelte';
  import Icon from '../../components/Icon.svelte';
  import { tooltip } from '../../components/tooltip.svelte';
  import type { Tab } from '../../ipc/bindings/Tab';
  import { type Box, stackColumns, stackTree, tileNeed } from '../../lib/fit';
  import { BASE, EASE, reduced } from '../../lib/motion';
  import { type Divider, layout as layOut, leaves, minOf, type Node, nodeAt, setSizes, type Split } from '../../lib/panels';
  import { modviewPlace } from '../modview/where.svelte';
  import { tileState } from '../player/players.svelte';
  import { drag } from './drag.svelte';
  import { theatre } from './theatre.svelte';
  import { fullBox, REST_MS } from './theatre';
  import { clampGrid, dividerKey, dragGrid, gridLine, gridTree, resized, sideShare, slimSizes } from './grid';
  import { dragged, layout } from './layout.svelte';
  import { gliding, glideFrom, type Spot } from './tileGlide';
  import TileView from './TileView.svelte';
  import { tabs, tiles } from './tabs.svelte';

  interface Props {
    tab: Tab;
    popout?: boolean;
    onsignin: () => void;
    /** V102-15 Kept playing out of sight. */
    background?: boolean;
    /** V114-M52 Kept out of sight, nothing playing (keptTabs.ts). */
    asleep?: boolean;
  }

  let { tab, popout = false, onsignin, background = false, asleep = false }: Props = $props();

  /** Smallest column or tile while dragging a divider, in px. */
  const MIN_PX = 140;
  /** The line between two tiles. */
  const LINE = 1;

  type Sizes = { columns: number[]; rows: number[][] };
  let live = $state<Sizes | null>(null);
  /** V119-14 The same for tiles in a tree. */
  let liveTree = $state.raw<Node | null>(null);
  const free = $derived<Node | null>(liveTree ?? tab.tree ?? null);
  const sizes = $derived<Sizes>(
    live ?? { columns: tab.columns.map((c) => c.size), rows: tab.columns.map((c) => c.tiles.map((t) => t.size)) },
  );

  let root = $state<HTMLElement>();
  let box = $state<Box>({ w: 0, h: 0 });
  /** V102-24 The columns shown one under the other, for now. */
  let stacked = $state(false);

  $effect(() => {
    const el = root;
    if (!el) return;
    // Measured now too, so the tiles never start at no size (a player would pick its
    // quality for it).
    const r = el.getBoundingClientRect();
    box = { w: r.width, h: r.height };
    const ro = new ResizeObserver(([e]) => (box = { w: e.contentRect.width, h: e.contentRect.height }));
    ro.observe(el);
    return () => ro.disconnect();
  });

  $effect(() => {
    // Not while a tile, panel or divider is being dragged.
    if (drag.item || live || liveTree) return;
    const b = box;
    if (b.w <= 0 || b.h <= 0) return;
    if (tab.tree) {
      const ids = leaves(tab.tree);
      stacked = stackTree(b, minOf(tab.tree, need), ids.map(need), untrack(() => stacked));
      return;
    }
    const columns = tab.columns.map((c) => ({
      size: c.size,
      tiles: c.tiles.map((t) => tileNeed(t.show.player || tileState(t.id).side !== null, t.show.chat && !tabs.chats.has(t.id))),
    }));
    stacked = stackColumns(b, columns, untrack(() => stacked));
  });

  const unlocked = $derived(layout.isUnlocked(tab.id) && !background && !asleep);

  /** V119-13 All the bars of the tab or none. They show while panels are moved: they're the handles. */
  const folded = $derived(!!tab.barsFolded && !unlocked);
  /** The button that folds them is there while the pointer is near the top, as Hide chat is over a player. */
  const NEAR_PX = 120;
  let near = $state(false);
  let restTimer: ReturnType<typeof setTimeout> | undefined;
  function stir(e: PointerEvent) {
    const now = !!root && e.clientY - root.getBoundingClientRect().top < NEAR_PX;
    if (near !== now) near = now;
    clearTimeout(restTimer);
    if (now) restTimer = setTimeout(() => (near = false), REST_MS);
  }
  function still() {
    clearTimeout(restTimer);
    near = false;
  }

  /** F13 Every tile by id, in a fixed order that no move changes. */
  const byId = $derived(new Map(tiles(tab).map((t) => [t.id, t])));
  const order = $derived([...byId.keys()].sort());
  /** D6 Offline channels shrink to a slim card; live ones get the room. */
  const offline = (id: string) => {
    const t = byId.get(id);
    return !!t && !t.feed && t.show.player && tabs.live[t.channel.id] !== undefined && !tabs.live[t.channel.id]?.stream;
  };
  /** V107-N6b A tile's least room, as the stacking above counts it. */
  const need = (id: string): Box => {
    const t = byId.get(id);
    return t ? tileNeed(t.show.player || tileState(t.id).side !== null, t.show.chat && !tabs.chats.has(t.id)) : { w: 0, h: 0 };
  };
  const tree = $derived(
    // V107-Z2 Slim columns stay slim while a divider is dragged: they widened on press and
    // narrowed again on release.
    clampGrid(gridTree(tab.columns, slimSizes(tab.columns, sizes, offline, box.w), stacked, free), box, need, LINE),
  );
  /** V108-N14 In theatre one tile has the whole tab; the others keep playing, hushed, at no size. */
  const inTheatre = $derived(theatre.tile !== null && byId.has(theatre.tile) && !background && !asleep);
  const laid = $derived.by(() => {
    const l = layOut(tree, box, LINE);
    if (!inTheatre || !theatre.tile) return l;
    return { ...l, panels: new Map([[theatre.tile, fullBox(box.w, box.h)]]), dividers: [] };
  });

  // V118-84 A ready-made layout: where every tile is drawn now is read before the page changes, so
  // another pick mid-way goes on from there. Then one layout and a transform per tile. Not with a
  // mod view in a tile: the player over it is placed by what's measured on screen.
  const cells = () => [...(root?.querySelectorAll<HTMLElement>(':scope > .cell') ?? [])];
  let boxes = '';
  let was: Map<string, Spot> | null = null;
  let moves: Animation[] = [];
  $effect.pre(() => {
    const now = JSON.stringify([...laid.panels]);
    untrack(() => {
      if (now === boxes) return;
      boxes = now;
      const glides = gliding.has(tab.id) && !background && !asleep && !reduced() && !tiles(tab).some((t) => modviewPlace.isIn(t.id));
      was = glides ? new Map(cells().map((c) => [c.dataset.cell!, c.getBoundingClientRect()])) : null;
    });
  });
  $effect(() => {
    void laid;
    // The same places again: what's under way goes on.
    if (!was) return;
    const from = was;
    was = null;
    for (const m of moves) m.cancel();
    moves = [];
    const all = cells().map((c) => ({ c, start: glideFrom(from.get(c.dataset.cell!), c.getBoundingClientRect()) }));
    for (const { c, start } of all) {
      if (start) moves.push(c.animate([{ transformOrigin: '0 0', transform: start }, { transformOrigin: '0 0', transform: 'none' }], { duration: BASE, easing: EASE }));
    }
    for (const d of root?.querySelectorAll(':scope > .divider') ?? []) moves.push(d.animate([{ opacity: 0 }, { opacity: 1 }], { duration: BASE, easing: EASE }));
  });

  /** Drags a divider between columns, or between tiles in a column. */
  function resize(e: PointerEvent, d: Divider) {
    if (e.button !== 0 || !root || !tree || stacked) return;
    const s = nodeAt(tree, d.path) as Split | null;
    if (!s || !('dir' in s)) return;
    e.preventDefault();
    const vertical = d.dir === 'row';
    const line = gridLine(d, tab.columns.length);
    const base: Sizes = { columns: [...sizes.columns], rows: sizes.rows.map((r) => [...r]) };
    // V119-14 A tree's dividers go by their split; its shown sizes are the ones to go on from.
    const whole = tab.tree ? tree : null;
    // V107-Z4 The grid's rect is read once and sizes change at most once a frame: each move
    // re-wrapped every chat in the tab, and a fast drag queued hundreds of layouts.
    const r = root.getBoundingClientRect();
    let at = 0;
    let frame = 0;
    const apply = () => {
      frame = 0;
      if (whole) liveTree = setSizes(whole, d.path, dragGrid(s, d, at, MIN_PX + LINE, need, LINE));
      else live = resized(base, line, dragGrid(s, d, at, MIN_PX + LINE, need, LINE));
    };
    const move = (ev: PointerEvent) => {
      at = vertical ? ev.clientX - r.left : ev.clientY - r.top;
      if (!frame) frame = requestAnimationFrame(apply);
    };
    const stop = () => {
      // The last move counts.
      if (frame) {
        cancelAnimationFrame(frame);
        apply();
      }
      removeEventListener('pointermove', move);
      removeEventListener('pointerup', up);
      removeEventListener('pointercancel', up);
      removeEventListener('blur', up);
      document.body.classList.remove('resizing', 'resizing-v');
      teardown = null;
    };
    // Also ends on a cancelled pointer or a lost window, and when this unmounts.
    // V107-Z2 The dragged sizes stay shown until the save is back: dropped at once, the tiles
    // jumped to the old sizes for a frame or two, then to the new.
    const up = () => {
      stop();
      if (liveTree) return saveTree(liveTree);
      const sent = live;
      if (!sent) return;
      void tabs.apply({ op: 'resize', tab: tab.id, columns: sent.columns, rows: sent.rows }).finally(() => {
        if (live === sent) live = null;
      });
    };
    teardown?.();
    teardown = () => {
      stop();
      live = null;
      liveTree = null;
    };
    document.body.classList.add(vertical ? 'resizing' : 'resizing-v');
    addEventListener('pointermove', move);
    addEventListener('pointerup', up);
    addEventListener('pointercancel', up);
    addEventListener('blur', up);
  }

  /** V119-14 As with the columns' sizes, shown until the save is back. */
  function saveTree(sent: Node) {
    liveTree = sent;
    void tabs.apply({ op: 'resizeTree', tab: tab.id, tree: sent }).finally(() => {
      if (liveTree === sent) liveTree = null;
    });
  }

  /** V110-F93 Arrow keys, Home and End on a focused divider: the same split maths and save as a drag. */
  function nudge(e: KeyboardEvent, d: Divider) {
    if (!tree || stacked || e.altKey || e.ctrlKey || e.metaKey) return;
    const by = dividerKey(e.key, e.shiftKey, d.dir === 'row');
    if (by === null) return;
    const s = nodeAt(tree, d.path) as Split | null;
    if (!s || !('dir' in s)) return;
    e.preventDefault();
    if (tab.tree) return saveTree(setSizes(tree, d.path, dragGrid(s, d, d.at + by, MIN_PX + LINE, need, LINE)));
    const base: Sizes = { columns: [...sizes.columns], rows: sizes.rows.map((r) => [...r]) };
    const sent = resized(base, gridLine(d, tab.columns.length), dragGrid(s, d, d.at + by, MIN_PX + LINE, need, LINE));
    live = sent;
    void tabs.apply({ op: 'resize', tab: tab.id, columns: sent.columns, rows: sent.rows }).finally(() => {
      if (live === sent) live = null;
    });
  }

  /** 0 to 100: how far along its split the divider sits. */
  const along = (d: Divider) => {
    const col = d.dir === 'row';
    const len = col ? d.rect.w : d.rect.h;
    return len > 0 ? Math.round(((d.at - (col ? d.rect.x : d.rect.y)) / len) * 100) : 0;
  };

  /** V119-14 The side of the whole tab a dragged tile would take. */
  const side = $derived(drag.item && drag.target?.kind === 'side' && drag.target.tab === tab.id && drag.target.zone !== 'center' ? drag.target.zone : null);
  const sideTile = $derived(drag.item?.kind === 'tile' ? drag.item.id : drag.item?.kind === 'panel' ? (drag.item.tile ?? null) : null);

  let teardown: (() => void) | null = null;
  onDestroy(() => {
    teardown?.();
    clearTimeout(restTimer);
  });

  const px = (n: number) => `${Math.round(n * 100) / 100}px`;
</script>

<div class="tab-wrap" data-tab-view={tab.id}>
  {#if unlocked}
    <div class="unlocked">
      <span>Drag a panel by its title bar onto a side of another, or to the edge of the tab for its full height or width.</span>
      {#if dragged(tab)}<Button variant="ghost" small icon="undo" onclick={() => layout.reset(tab)}>Reset layout</Button>{/if}
      <Button variant="primary" small icon="lock" onclick={() => layout.setUnlocked(tab.id, false)}>Done</Button>
    </div>
  {/if}
  <!-- svelte-ignore a11y_no_static_element_interactions (V119-13: only where the pointer is, nothing to operate) -->
  <div class="tab-view" class:stacked class:folded data-tiles-of={tab.id} bind:this={root} onpointermove={stir} onpointerleave={still}>
    {#each order as id (id)}
      {@const r = laid.panels.get(id)}
      {@const tile = byId.get(id)}
      {#if tile}
        {@const aside = inTheatre && id !== theatre.tile}
        <div
          class="cell"
          data-cell={id}
          class:aside
          style:left={px(r?.x ?? 0)}
          style:top={px(r?.y ?? 0)}
          style:width={px(r?.w ?? 0)}
          style:height={px(r?.h ?? 0)}
        >
          <TileView {tile} {tab} {popout} {onsignin} {background} {asleep} />
        </div>
      {/if}
    {/each}
    {#each laid.dividers as d (`${d.path.join('.')}:${d.index}`)}
      {@const col = d.dir === 'row'}
      <!-- V110-F93 A focusable separator is a window splitter (ARIA), which Svelte doesn't know. -->
      <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
      <div
        class="divider"
        role="separator"
        aria-orientation={col ? 'vertical' : 'horizontal'}
        aria-label={col ? 'Resize columns' : 'Resize tiles'}
        aria-valuenow={along(d)}
        aria-valuemin={0}
        aria-valuemax={100}
        tabindex={stacked ? -1 : 0}
        class:col
        class:row={!col}
        style:left={px(col ? d.at - LINE / 2 : d.rect.x + LINE / 2)}
        style:top={px(col ? d.rect.y + LINE / 2 : d.at - LINE / 2)}
        style:width={px(col ? LINE : d.rect.w - LINE)}
        style:height={px(col ? d.rect.h - LINE : LINE)}
        onpointerdown={(e) => resize(e, d)}
        onkeydown={(e) => nudge(e, d)}
      ></div>
    {/each}
    {#if !unlocked && !inTheatre && !background && !asleep && !drag.item}
      {@const label = folded ? 'Show bars' : 'Hide bars'}
      <button
        class="bars-toggle"
        class:near
        aria-label={label}
        use:tooltip={{ label, hint: 'All stream and chat bars of this tab.' }}
        onpointermove={(e) => e.stopPropagation()}
        onpointerenter={() => clearTimeout(restTimer)}
        onclick={() => void tabs.apply({ op: 'foldBars', tab: tab.id, folded: !folded })}
      >
        <!-- V119-31 What it hides, so it isn't taken for Hide chat when the chat is on top too. -->
        <Icon name="panelBar" size={16} />
        <Icon name={folded ? 'arrowDownToBar' : 'arrowUpToBar'} size={16} />
      </button>
    {/if}
    {#if side}<div class="side {side}" style:--rest="{100 - sideShare(tree, side, sideTile) * 100}%"></div>{/if}
  </div>
</div>

<style>
  .tab-wrap {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .unlocked {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 10px;
    padding: 4px 8px 4px 12px;
    background: var(--accent-dim);
    border-bottom: 1px solid var(--border);
    font-size: 0.8rem;
  }
  .unlocked span {
    flex: 1;
    min-width: 0;
  }
  .tab-view {
    position: relative;
    flex: 1;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
  }
  .cell {
    position: absolute;
    display: flex;
  }
  /* V108-N14 Out of sight while another tile is in theatre; still playing, hushed, chat and mod view still mounted (the cell is 0 px, so its player goes to the away state). */
  .aside {
    visibility: hidden;
    pointer-events: none;
  }
  /* V119-13 Out of sight, still there: an open search or a menu's place isn't lost. */
  .folded :global([data-tile-head]) {
    display: none;
  }
  /* As the Hide chat button (StreamSide), on the edge the bars go to. */
  .bars-toggle {
    position: absolute;
    top: 44px;
    left: 50%;
    z-index: 5;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    width: 60px;
    height: 32px;
    margin-left: -30px;
    padding: 0;
    background: color-mix(in srgb, var(--elevated) 65%, transparent);
    border: 1px solid color-mix(in srgb, var(--border-strong) 70%, transparent);
    border-radius: var(--r-control);
    color: var(--text);
    opacity: 0;
    pointer-events: none;
    transition: opacity calc(var(--slow) * 2) ease-in-out;
  }
  .folded .bars-toggle {
    top: 8px;
  }
  .bars-toggle.near,
  .bars-toggle:hover,
  .bars-toggle:focus-visible {
    opacity: 1;
    pointer-events: auto;
    transition-duration: var(--fast);
  }
  .bars-toggle:hover {
    background: color-mix(in srgb, var(--elevated) 90%, transparent);
  }
  /* A chat folded away above its stream has its own button up there. */
  .folded :global(.chat-toggle.top) {
    top: 48px;
  }
  @media (prefers-reduced-motion: reduce) {
    .bars-toggle {
      transition: none;
    }
  }
  /* V119-14 A drop mark like a tile's (TileView), along the whole tab. */
  .side {
    position: absolute;
    z-index: var(--z-panel);
    background: var(--accent-wash);
    border: 2px solid var(--accent-border);
    border-radius: var(--r-control);
    pointer-events: none;
  }
  .side.left {
    inset: 0 var(--rest) 0 0;
  }
  .side.right {
    inset: 0 0 0 var(--rest);
  }
  .side.top {
    inset: 0 0 var(--rest) 0;
  }
  .side.bottom {
    inset: var(--rest) 0 0 0;
  }
  .divider {
    position: absolute;
    background: var(--border-strong);
  }
  /* V102-24 One under the other: plain lines, nothing to drag. */
  .stacked .divider {
    pointer-events: none;
  }
  /* A wider grip, only across the divider: past its ends it made the page 3 px taller. */
  .divider::after {
    content: '';
    position: absolute;
  }
  .col::after {
    inset: 0 -3px;
  }
  .row::after {
    inset: -3px 0;
  }
  .divider:hover {
    background: var(--accent-border);
  }
  .col {
    cursor: col-resize;
  }
  .row {
    cursor: row-resize;
  }
  :global(body.resizing) {
    cursor: col-resize;
  }
  :global(body.resizing-v) {
    cursor: row-resize;
  }
  :global(body.resizing *),
  :global(body.resizing-v *) {
    pointer-events: none;
  }
</style>
