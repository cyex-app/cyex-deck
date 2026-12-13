<!-- V115-H1 A long list or auto-fill grid that builds only the rows near the view (one view
     height above and below), with space for the rest, so the page's scrollbar and its saved
     spot stay exact. It scrolls with the page around it: no scroller of its own. Items stay
     keyed, tab order is the page's, and a focused item that leaves the window hands its focus
     to the list. Up to ALL items are all built. -->
<script lang="ts" module>
  /** V115-H1 Measured row heights by `memo` name, for the session. */
  const remembered = new Map<string, Readonly<Record<number, number>>>();
</script>

<script lang="ts" generics="T">
  import type { Snippet } from 'svelte';

  import { addSpotFinder } from '../lib/scrollSpot';
  import { autoFill, heightFor, itemRange, learn, rowRanks, rowTops, spacers, trackCount, visibleRows } from '../lib/windowing';

  interface Props<T> {
    items: readonly T[];
    key: (t: T) => string;
    /** The narrowest column of `repeat(auto-fill, minmax(min, 1fr))`; none: one column. */
    min?: number;
    rowGap?: number;
    colGap?: number;
    /** Taller items rank higher (e.g. +1 with a category line, +2 with tags). Default: all the same. */
    rank?: (t: T) => number;
    /** A row's height until one is measured. */
    estimate?: number;
    /** Remembers the measured heights under this name for the session, so a view that comes
     *  back lays out as it was and its saved scroll spot lands on the same rows. */
    memo?: string;
    item: Snippet<[T]>;
  }

  let { items, key, min, rowGap = 0, colGap = 0, rank, estimate = 200, memo, item }: Props<T> = $props();

  const ALL = 60;
  // The heights at mount; a new `memo` later changes nothing (none of the lists swaps it).
  // svelte-ignore state_referenced_locally
  const known = memo ? remembered.get(memo) : undefined;

  let host = $state<HTMLDivElement>();
  let cols = $state(1);
  // The view in list coordinates, and its height (the overscan each way).
  let top = $state(0);
  let bottom = $state(1200);
  let viewH = $state(800);
  /** Measured row height by rank. */
  let heights = $state.raw<Readonly<Record<number, number>>>(known ?? {});

  const ranks = $derived(rowRanks(items.length, cols, rank ? (i) => rank(items[i]) : () => 0));
  const tops = $derived(rowTops(ranks, (r) => heightFor(heights, r, estimate), rowGap));
  const span = $derived(items.length <= ALL ? { first: 0, last: ranks.length - 1 } : visibleRows(tops, rowGap, top - viewH, bottom + viewH));
  // Numbers, so a scroll that keeps the same rows rebuilds nothing.
  const first = $derived(span.first);
  const last = $derived(span.last);
  const range = $derived(itemRange({ first, last }, cols, items.length));
  const shown = $derived(items.slice(range[0], range[1]));
  const pad = $derived(spacers(tops, rowGap, { first, last }));
  const template = $derived(min ? `repeat(auto-fill, minmax(${min}px, 1fr))` : 'minmax(0, 1fr)');

  // The first cell of each built row reports the row's height for its rank.
  const rankOf = new WeakMap<Element, number>();
  let sizes: ResizeObserver | undefined;

  function measure(node: HTMLElement, r: number) {
    const watch = (next: number) => {
      rankOf.set(node, next);
      sizes?.unobserve(node);
      // Observing again reports the size at once, for the new rank too.
      if (next >= 0) sizes?.observe(node);
    };
    watch(r);
    return {
      update(next: number) {
        if (next !== rankOf.get(node)) watch(next);
      },
      destroy() {
        sizes?.unobserve(node);
      },
    };
  }

  const rowRank = (i: number) => (i % cols === 0 ? (ranks[Math.floor((range[0] + i) / cols)] ?? -1) : -1);

  function scrollerOf(el: HTMLElement): HTMLElement | null {
    for (let p = el.parentElement; p; p = p.parentElement) {
      const o = getComputedStyle(p).overflowY;
      if (o === 'auto' || o === 'scroll' || o === 'overlay') return p;
    }
    return null;
  }

  $effect(() => {
    const el = host;
    if (!el) return;
    const scroller = scrollerOf(el);
    let frame = 0;

    const read = () => {
      frame = 0;
      const h = el.getBoundingClientRect();
      const s = scroller?.getBoundingClientRect() ?? { top: 0, bottom: innerHeight, height: innerHeight };
      top = s.top - h.top;
      bottom = s.bottom - h.top;
      viewH = s.height;
    };
    const later = () => {
      if (!frame) frame = requestAnimationFrame(read);
    };
    const columns = () => {
      if (!min) return (cols = 1);
      // The columns CSS laid out; unlaid (hidden) it still reads "repeat(…)": count from the width then.
      const t = getComputedStyle(el).gridTemplateColumns;
      cols = t.includes('(') ? autoFill(el.clientWidth, min, colGap) : trackCount(t);
    };

    sizes = new ResizeObserver((entries) => {
      const fresh: Record<number, number> = {};
      for (const e of entries) {
        const r = rankOf.get(e.target);
        const h = e.borderBoxSize?.[0]?.blockSize ?? (e.target as HTMLElement).offsetHeight;
        // Hidden (0) says nothing about the row.
        if (r !== undefined && r >= 0 && h > 0) fresh[r] = h;
      }
      const next = learn(heights, fresh);
      if (next === heights) return;
      heights = next;
      if (memo) remembered.set(memo, next);
    });
    for (const cell of el.children) {
      const r = rankOf.get(cell);
      if (r !== undefined && r >= 0) sizes.observe(cell);
    }

    // The list's own width (columns) and anything above it in the page moving it.
    const moved = new ResizeObserver(() => {
      columns();
      later();
    });
    moved.observe(el);
    const watchPage = () => {
      if (!scroller) return;
      moved.observe(scroller);
      for (const child of scroller.children) moved.observe(child);
    };
    watchPage();
    const added = new MutationObserver(watchPage);
    if (scroller) added.observe(scroller, { childList: true });
    const target: EventTarget = scroller ?? window;
    target.addEventListener('scroll', later, { passive: true });

    // V115-08 Where a card that isn't built is, so a view coming back at another width can find it.
    const unfind = addSpotFinder(el, (k) => {
      const i = items.findIndex((t) => key(t) === k);
      return i < 0 ? null : (tops[Math.floor(i / Math.max(1, cols))] ?? null);
    });

    columns();
    read();
    return () => {
      unfind();
      cancelAnimationFrame(frame);
      target.removeEventListener('scroll', later);
      added.disconnect();
      moved.disconnect();
      sizes?.disconnect();
      sizes = undefined;
    };
  });

  // A focused item about to leave the window (scrolled far off, or moved there by a refresh)
  // gives its focus to the list, so Tab goes on from here instead of from the top of the page.
  $effect.pre(() => {
    const keep = new Set(shown.map(key));
    const el = host;
    const active = document.activeElement;
    // A blur the window didn't see (it wasn't focused) leaves the tabindex: drop it here too.
    if (el && active !== el && el.hasAttribute('tabindex')) el.removeAttribute('tabindex');
    if (!el || !active || active === el || !el.contains(active)) return;
    const cell = active.closest<HTMLElement>('[data-key]');
    if (cell && keep.has(cell.dataset.key ?? '')) return;
    // Focusable only while it holds the focus: a click between the cards focuses nothing, as before.
    el.tabIndex = -1;
    el.addEventListener('blur', () => el.removeAttribute('tabindex'), { once: true });
    el.focus({ preventScroll: true });
  });
</script>

<div
  class="win"
  bind:this={host}
  style:grid-template-columns={template}
  style:gap="{rowGap}px {colGap}px"
  style:padding-top="{pad.above}px"
  style:padding-bottom="{pad.below}px"
>
  {#each shown as it, i (key(it))}
    <div class="cell" data-key={key(it)} use:measure={rowRank(i)}>{@render item(it)}</div>
  {/each}
</div>

<style>
  .win {
    display: grid;
    outline: none;
  }
  /* Stretched to its row, like the item was before; the item fills it. */
  .cell {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    min-width: 0;
  }
</style>
