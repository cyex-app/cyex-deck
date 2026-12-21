<!-- Channel tabs (1.10) on any side of the window (U5), with groups, size (1.24),
     several selected at once (Ctrl or Shift click), dragging to reorder and the mouse
     wheel to step through them (V102-04). Across the
     top or bottom, tabs wrap onto more rows of one height (V101-38), up to the set number
     of rows and then a scrollbar, or all of them (F16); in the title bar the gaps between
     them still drag the window. "Only live tabs" leaves offline ones out (F17). -->
<script lang="ts">
  import { onDestroy, untrack } from 'svelte';

  import IconButton from '../../components/IconButton.svelte';
  import { openMenu } from '../../components/menu.svelte';
  import { tooltip } from '../../components/tooltip.svelte';
  import type { Tab } from '../../ipc/bindings/Tab';
  import { BASE, byKeyboard, EASE, reduced } from '../../lib/motion';
  import { settings } from '../../lib/settings.svelte';
  import { openAdd, openEdit } from './dialog.svelte';
  import GroupChip from './GroupChip.svelte';
  import { GROUP_COLORS } from './groupColors';
  import { type BarItem, reuseItems, sameSet } from './barItems';
  import { barMaxHeight, plusFits } from './barLayout';
  import { stepTab, WheelSteps } from './cycle';
  import { slideDeltas, type Spot } from './slide';
  import { inScrollbar, scrollBox, WHEEL_REACH } from './scrollZone';
  import { barMenu, groupMenu, tabMenu } from './menus';
  import TabItem from './TabItem.svelte';
  import { tabs, tiles } from './tabs.svelte';
  import { scrollWithin } from '../../lib/scrollWithin';

  interface Props {
    vertical?: boolean;
    /** In the title bar. */
    chrome?: boolean;
    /** The tab on screen, `null` while a fixed view (home, settings) shows. */
    current: string | null;
    onopen: (id: string) => void;
    /** V106-26 Set by the window for a left bar; else the tab size's width. */
    width?: number;
    /** V110-F42 One row, whatever the setting (Above chat in a narrow column or short window). */
    oneRow?: boolean;
  }

  let { vertical = false, chrome = false, current, onopen, width, oneRow = false }: Props = $props();

  type Item = BarItem;

  const DENSITY = {
    comfortable: { h: 32, pad: 12, font: '0.86rem', width: 200, gap: 2, inner: 6, barPad: 6, chipPad: 8, x: 18, pull: -4, rowG: 3 },
    normal: { h: 28, pad: 10, font: '0.83rem', width: 176, gap: 2, inner: 6, barPad: 6, chipPad: 8, x: 18, pull: -4, rowG: 3 },
    /** V116-12 Tighter: 4 px either side of a name, 1 px for the divider, 22 px rows, 4 px bar inset. */
    compact: { h: 22, pad: 4, font: '0.78rem', width: 148, gap: 1, inner: 4, barPad: 4, chipPad: 6, x: 16, pull: -3, rowG: 2 },
  };
  const size = $derived(DENSITY[settings.v.appearance.tabDensity]);
  /** V106 a-7 A side bar's rows stack 2px apart: an even height keeps every row (and its divider)
   * on whole device pixels at 150 %; 23 + 2 put every other one between two. */
  const rowH = $derived(vertical ? size.h + (size.h % 2) : size.h);
  /** F16 A row is a tab and its gaps above and below (`--row-g`). In the title bar the
   * first row is as tall as the bar anyway. */
  const maxHeight = $derived.by(() => {
    if (vertical) return undefined;
    const a = settings.v.appearance;
    const rows = oneRow ? barMaxHeight('limit', 1, size.h + 2 * size.rowG) : barMaxHeight(a.tabRows, a.tabMaxRows, size.h + 2 * size.rowG);
    return chrome && a.tabRows === 'limit' ? `max(var(--row, 0px), ${rows})` : rows;
  });
  /** F17 V115-T3 The same set while the same tabs are left out, so a switch doesn't rebuild the rows. */
  let lastHidden = new Set<string>();
  const hidden = $derived.by(() => (lastHidden = sameSet(lastHidden, tabs.hidden(current))));
  /** The one tab Tab reaches: the shown one, else the first. */
  const stopId = $derived.by(() => {
    const ids = items.flatMap((i) => (i.kind === 'tab' ? [i.tab.id] : []));
    return current && ids.includes(current) ? current : (ids[0] ?? null);
  });

  /** V115-T3 Rows that didn't change stay the same objects (barItems.ts). */
  let lastItems: Item[] = [];
  const items = $derived.by(() => (lastItems = reuseItems(lastItems, buildItems())));

  function buildItems(): Item[] {
    const out: Item[] = [];
    let last: string | null = null;
    for (const tab of tabs.list) {
      if (hidden.has(tab.id)) continue;
      const group = tabs.group(tab.group);
      if (group && group.id !== last) {
        out.push({ kind: 'group', group, count: tabs.list.filter((t) => t.group === group.id).length });
      }
      last = group?.id ?? null;
      if (group?.collapsed && tab.id !== current) continue;
      out.push({ kind: 'tab', tab, color: group ? GROUP_COLORS[group.color].css : undefined });
    }
    return out;
  }

  let selected = $state<Set<string>>(new Set());
  let anchor: string | null = null;
  let bar = $state<HTMLElement>();
  let addEl = $state<HTMLElement>();

  // Keep the shown tab in view when the bar scrolls.
  $effect(() => {
    void oneRow; // V110-F80 a bar that turns one row (Above chat, narrow window) keeps the shown tab in view
    if (!current || !bar) return;
    const tab = bar.querySelector<HTMLElement>(`[data-tab-id="${CSS.escape(current)}"]`);
    if (!tab) return;
    scrollWithin(tab, 'nearest');
    // V108-F59d Past the row cap the "+" sits on a row below the last tab: when both fit, show it too.
    if (addEl && !vertical && plusFits(tab.getBoundingClientRect().top, addEl.getBoundingClientRect().bottom, bar.clientHeight)) scrollWithin(addEl, 'nearest');
  });

  // V102-04 The wheel over the bar steps through tabs: down is the next one, up the one
  // before, wrapping around at the ends (V107-H15). It doesn't scroll the bar; the shown tab stays in view.
  const wheel = new WheelSteps();
  $effect(() => {
    const el = bar;
    if (!el) return;
    const onwheel = (e: WheelEvent) => {
      if (e.ctrlKey) return;
      // V110-U51 On the scrollbar, or just beside it, the wheel scrolls the bar.
      if (inScrollbar(scrollBox(el), e.clientX, WHEEL_REACH)) return;
      e.preventDefault();
      const delta = Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : e.deltaY;
      const by = wheel.step(delta, e.deltaMode !== WheelEvent.DOM_DELTA_PIXEL, e.timeStamp);
      const next = stepTab(tabs.shownIds(current), current, by, true);
      if (next) onopen(next);
    };
    // V110-U51 A press on the scrollbar drags its thumb, not the window: Tauri's drag-region
    // handler listens on the document, so stopping the press here keeps it from moving the window.
    const ondown = (e: MouseEvent) => {
      if (inScrollbar(scrollBox(el), e.clientX)) e.stopPropagation();
    };
    el.addEventListener('wheel', onwheel, { passive: false });
    el.addEventListener('mousedown', ondown);
    return () => {
      el.removeEventListener('wheel', onwheel);
      el.removeEventListener('mousedown', ondown);
    };
  });

  // Empty title-bar space beside the tabs (the drag area) opens the bar menu too.
  // V110-U54 The header is looked up on the click: the "Above chat" bar moves in and out of it.
  $effect(() => {
    if (!chrome || !bar) return;
    const el = bar;
    const on = (e: MouseEvent) => {
      const head = el.closest('header');
      const t = e.target as HTMLElement;
      if (!head || e.defaultPrevented || !(t === head || (t.classList.contains('fill') && t.parentElement === head))) return;
      e.preventDefault();
      openMenu(e, barMenu());
    };
    document.addEventListener('contextmenu', on);
    return () => document.removeEventListener('contextmenu', on);
  });

  // V108-F57h Tabs that are gone (closed elsewhere, from the menu) leave the selection.
  $effect(() => {
    const ids = new Set(tabs.list.map((t) => t.id));
    const stale = untrack(() => [...selected].filter((id) => !ids.has(id)));
    if (stale.length) selected = new Set([...untrack(() => selected)].filter((id) => ids.has(id)));
  });

  function select(tab: Tab, e: MouseEvent) {
    const visible = items.flatMap((i) => (i.kind === 'tab' ? [i.tab.id] : []));
    if (e.ctrlKey) {
      const next = new Set(selected.size ? selected : current ? [current] : []);
      if (next.has(tab.id)) next.delete(tab.id);
      else next.add(tab.id);
      selected = next;
      anchor = tab.id;
      return;
    }
    if (e.shiftKey && (anchor ?? current)) {
      const a = visible.indexOf((anchor ?? current)!);
      const b = visible.indexOf(tab.id);
      if (a >= 0 && b >= 0) {
        selected = new Set(visible.slice(Math.min(a, b), Math.max(a, b) + 1));
        return;
      }
    }
    selected = new Set();
    anchor = tab.id;
    onopen(tab.id);
  }

  function menuFor(tab: Tab, e: MouseEvent) {
    const many = selected.has(tab.id) && selected.size > 1;
    const targets = many ? tabs.list.filter((t) => selected.has(t.id)) : [tab];
    // Under the tab, never over it (V102-03); from the keyboard too.
    const anchor = (e.currentTarget as HTMLElement | null)?.closest?.('[data-tab-id]');
    if (anchor) openMenu(anchor, tabMenu(tab, targets), 'start');
    else openMenu(e, tabMenu(tab, targets));
  }

  // V110-A-idea A close with the mouse: the tabs after it slide into the gap. A key close, and
  // Reduce motion, move at once. The close can wait for a confirm, so the slide waits for the tab to go.
  let slide: { id: string; spots: Map<string, Spot> } | null = null;
  let slideTimer: ReturnType<typeof setTimeout> | undefined;
  const spots = () => {
    const out = new Map<string, Spot>();
    for (const el of bar?.querySelectorAll<HTMLElement>('[data-tab-id]') ?? []) {
      const r = el.getBoundingClientRect();
      out.set(el.dataset.tabId!, { x: r.left, y: r.top });
    }
    return out;
  };
  $effect(() => {
    void items;
    if (!slide || !bar || bar.querySelector(`[data-tab-id="${CSS.escape(slide.id)}"]`)) return;
    const moved = slideDeltas(slide.spots, spots());
    slide = null;
    clearTimeout(slideTimer);
    for (const [id, d] of moved)
      bar.querySelector<HTMLElement>(`[data-tab-id="${CSS.escape(id)}"]`)?.animate(
        [{ transform: `translate(${d.x}px, ${d.y}px)` }, { transform: 'none' }],
        { duration: BASE, easing: EASE },
      );
  });
  onDestroy(() => clearTimeout(slideTimer));

  function close(tab: Tab) {
    if (selected.has(tab.id)) selected = new Set([...selected].filter((id) => id !== tab.id));
    if (bar && !byKeyboard() && !reduced()) {
      slide = { id: tab.id, spots: spots() };
      clearTimeout(slideTimer);
      slideTimer = setTimeout(() => (slide = null), 3000);
    }
    tabs.close([tab.id]);
  }

  /** Right-click between tabs; tabs and group chips open their own menus. */
  function onbarmenu(e: MouseEvent) {
    if (e.defaultPrevented) return;
    e.preventDefault();
    openMenu(e, barMenu());
  }

</script>

<div
  class="bar"
  class:vertical
  class:chrome
  data-tab-bar
  data-tauri-drag-region={chrome ? '' : undefined}
  role="tablist"
  aria-label="Tabs"
  aria-orientation={vertical ? 'vertical' : 'horizontal'}
  tabindex="-1"
  bind:this={bar}
  style:--tab-h="{rowH}px"
  style:--tab-pad="{size.pad}px"
  style:--tab-font={size.font}
  style:--tab-gap="{size.gap}px"
  style:--pill-gap="{size.inner}px"
  style:--chip-pad="{size.chipPad}px"
  style:--bar-pad="{size.barPad}px"
  style:--x-size="{size.x}px"
  style:--x-pull="{size.pull}px"
  style:--row-g={vertical ? undefined : `${size.rowG}px`}
  style:--bar-w="{width ?? size.width}px"
  style:max-height={maxHeight}
  oncontextmenu={onbarmenu}
>
  {#each items as item (item.kind === 'tab' ? item.tab.id : `g:${item.group.id}`)}
    {#if item.kind === 'group'}
      <GroupChip
        group={item.group}
        count={item.count}
        {vertical}
        onmenu={(e) => openMenu(e, groupMenu(item.group))}
      />
    {:else}
      <TabItem
        tab={item.tab}
        active={item.tab.id === current}
        selected={selected.has(item.tab.id)}
        stop={item.tab.id === stopId}
        {vertical}
        groupColor={item.color}
        onselect={(e) => select(item.tab, e)}
        onedit={() => openEdit(item.tab.id, tiles(item.tab)[0].id)}
        onclose={() => close(item.tab)}
        onmenu={(e) => menuFor(item.tab, e)}
      />
    {/if}
  {/each}
  {#if hidden.size}
    <button
      class="offline"
      use:tooltip={{ label: 'Only live tabs', hint: 'Click to show offline tabs too.' }}
      onclick={() => void settings.patch('appearance', { tabOnlyLive: false })}
    >
      {hidden.size} offline
    </button>
  {/if}
  <div class="add" bind:this={addEl}>
    <IconButton icon="plus" label="Add a tab" hint="Any channel, by name, user id or link." size={15} onclick={() => openAdd()} />
  </div>
</div>

<style>
  /* Rows stretch to fill a taller parent, so one row in the title bar is as tall as the
     bar and reaches its top edge (V101-19). No side padding: the divider before a row's
     first tab falls outside and is clipped. */
  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: stretch;
    align-content: stretch;
    column-gap: var(--tab-gap, 2px);
    min-width: 0;
    overflow-x: hidden;
    overflow-y: auto;
  }
  /* v1.07 t1 The app's own thin thumb. `scrollbar-width` would switch WebView2 to the native
     bar with arrow buttons and drop the ::-webkit-scrollbar look. */
  .bar::-webkit-scrollbar {
    width: 8px;
  }
  /* V108-F44 Room for one tab (TabItem min 88px) and the plus, so the plus stays on the first row. */
  .chrome {
    flex: 0 1 auto;
    min-width: 126px;
    align-self: stretch;
  }
  /* V108-F44b The bar is as wide as its content here. TabItem's percentage floor counts as
     nothing when that width is worked out, so the plus wrapped with two short tabs.
     V108-F44c No floor at all: each tab is as wide as its name (an 88 px floor padded short
     names out); a full row wraps whole tabs. */
  .chrome :global(.tab) {
    max-width: 200px;
  }
  /* V108-F59f The row under the title bar (narrow window) is sized the same way: no 88 px floor. */
  .bar:not(.vertical) :global(.tab) {
    min-width: 0;
  }
  /* V117-23 Rounded: a tab row of its own (under the stream, or under a narrow title bar)
     starts 4 px in, so the first tab's rounded pill doesn't touch the window's edge. Sharp
     keeps the flush row. */
  :global([data-corners='rounded']) .bar:not(.vertical):not(.chrome) {
    padding-inline: 4px;
  }
  .vertical {
    flex-direction: column;
    flex-wrap: nowrap;
    align-content: normal;
    gap: 2px;
    width: var(--bar-w);
    max-height: none;
    flex: none;
    padding: var(--bar-pad);
  }
  .add {
    display: flex;
    flex: none;
    align-self: center;
  }
  /* As tall as a tab, so the row it ends up in is no taller than the others. */
  .add :global(.icon-btn) {
    height: var(--tab-h);
  }
  .vertical .add {
    align-self: flex-start;
  }
  /* F17 How many tabs "Only live tabs" leaves out; a click shows them again. */
  .offline {
    flex: none;
    align-self: center;
    height: calc(var(--tab-h) - 6px);
    padding: 0 8px;
    background: none;
    border: 1px dashed var(--border-strong);
    border-radius: var(--r-control);
    color: var(--dim);
    font-size: 0.75rem;
    font-weight: 600;
    white-space: nowrap;
  }
  .offline:hover {
    color: var(--text);
    background: var(--surface-hover);
  }
  .vertical .offline {
    align-self: flex-start;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
