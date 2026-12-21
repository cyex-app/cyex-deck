<!-- C6 The list of suggestions above the message box, as wide as it; below it or shorter
     when there's no room above (V102-03). V108-N09 As a row: one line of chips, as wide as the box. -->
<script lang="ts">
  import { scrollBehavior } from '../../lib/motion';
  import { density } from '../../lib/density.svelte';
  import { formatNumber } from '../../lib/format';
  import { floating } from '../../lib/place';
  import EmojiImg from './EmojiImg.svelte';
  import { settings } from '../../lib/settings.svelte';
  import type { SuggestStyle } from './suggestKeys';
  import type { Item } from './suggestions';
  import { emoteImg } from './urls';
  import { scrollWithin } from '../../lib/scrollWithin';

  interface Props {
    /** V110-F86 The list's id; its rows are `<id>-<n>` (the box points at the active one). */
    id: string;
    items: Item[];
    index: number;
    /** V110-A-idea Matches not shown: "+N more". */
    more?: number;
    onpick: (i: number) => void;
    /** The message box's row. */
    anchor: HTMLElement | undefined;
    /** V108-N09 */
    style?: SuggestStyle;
  }

  let { id, items, index, more: rest = 0, onpick, anchor, style = 'list' }: Props = $props();
  const row = $derived(style === 'row');

  const theme = $derived(settings.v.appearance.theme);
  let box = $state<HTMLElement>();
  /** V108-N09 The row's scroller, and which of its ends hide chips. */
  let strip = $state<HTMLElement>();
  let more = $state({ left: false, right: false });

  function measure() {
    if (!strip) return;
    const max = strip.scrollWidth - strip.clientWidth;
    more = { left: strip.scrollLeft > 1, right: strip.scrollLeft < max - 1 };
  }

  /** A vertical wheel over the row scrolls it sideways. */
  function wheelSideways(node: HTMLElement) {
    const h = (e: WheelEvent) => {
      if (Math.abs(e.deltaY) <= Math.abs(e.deltaX) || node.scrollWidth <= node.clientWidth) return;
      e.preventDefault();
      node.scrollLeft += e.deltaY;
    };
    node.addEventListener('wheel', h, { passive: false });
    return { destroy: () => node.removeEventListener('wheel', h) };
  }

  $effect(() => {
    void items;
    if (!row || !strip) return;
    measure();
    const size = new ResizeObserver(measure);
    size.observe(strip);
    return () => size.disconnect();
  });

  // Arrowing past the visible rows keeps the active one in view.
  $effect(() => {
    void index;
    const on = box?.querySelector<HTMLElement>('[aria-selected="true"]');
    if (on) scrollWithin(on, 'nearest', scrollBehavior(), row ? 'x' : 'y');
  });
</script>

{#snippet chips()}
  {#each items as item, i (item.value)}
    <button
      id={`${id}-${i}`}
      class="item"
      class:on={i === index}
      role="option"
      aria-selected={i === index}
      onmousedown={(e) => {
        e.preventDefault();
        onpick(i);
      }}
    >
      {#if item.emote}
        <img src={emoteImg(item.emote.provider, item.emote.id, theme, { animated: item.emote.animated, scale: density.scale }).src} alt="" />
      {:else if item.glyph}<span class="glyph"><EmojiImg char={item.glyph} /></span>{/if}
      {item.label}
      {#if item.hint}<span class="hint">{item.hint}</span>{/if}
    </button>
  {/each}
  {#if rest > 0}<span class="rest" aria-hidden="true">+{formatNumber(rest)} more</span>{/if}
{/snippet}

<div {id} class="suggest" class:row bind:this={box} role="listbox" aria-orientation={row ? 'horizontal' : 'vertical'} use:floating={{ anchor, side: 'above', gap: 4, matchWidth: true }}>
  {#if row}
    <div class="strip" class:fade-l={more.left} class:fade-r={more.right} bind:this={strip} onscroll={measure} use:wheelSideways>
      {@render chips()}
    </div>
  {:else}
    {@render chips()}
  {/if}
</div>

<style>
  .suggest {
    position: fixed;
    z-index: var(--z-popover);
    max-height: 260px;
    overflow-y: auto;
    padding: 4px;
    background: var(--elevated);
    border: 1px solid var(--border-strong);
    border-radius: var(--r-surface);
    box-shadow: var(--shadow-pop);
  }
  /* V108-N09 One line, newest match first; scrolls sideways when it is longer than the box. */
  .suggest.row {
    max-height: none;
    padding: 0;
    overflow: hidden;
  }
  .strip {
    display: flex;
    gap: 2px;
    padding: 4px;
    overflow: auto hidden;
    scrollbar-width: none;
  }
  /* L28 Older WebKit has no scrollbar-width. */
  @supports not (scrollbar-width: none) {
    .strip::-webkit-scrollbar {
      display: none;
    }
  }
  /* A soft edge where chips are hidden. */
  .strip.fade-l {
    mask-image: linear-gradient(to right, transparent, #000 24px);
  }
  .strip.fade-r {
    mask-image: linear-gradient(to left, transparent, #000 24px);
  }
  .strip.fade-l.fade-r {
    mask-image: linear-gradient(to right, transparent, #000 24px, #000 calc(100% - 24px), transparent);
  }
  /* V110-A-idea */
  .suggest:not(.row) .rest {
    display: block;
  }
  .rest {
    flex: none;
    padding: 3px 8px;
    color: var(--dim);
    font-size: 0.75rem;
    white-space: nowrap;
  }
  .row .item {
    flex: none;
    width: auto;
    white-space: nowrap;
  }
  .row .hint {
    display: none;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    height: 30px;
    padding: 0 8px;
    background: none;
    border: 0;
    border-radius: var(--r-inner-3);
    text-align: left;
  }
  /* V110-F86 One cell width for every picture, so labels line up. */
  .item img {
    flex: none;
    width: 28px;
    height: 22px;
    object-fit: contain;
  }
  .glyph {
    flex: none;
    width: 28px;
    font-size: 18px;
    text-align: center;
  }
  /* V110-N17 Twemoji like chat, so country flags draw as flags. */
  .glyph :global(.emoji-img) {
    height: 20px;
    vertical-align: middle;
  }
  .hint {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    margin-left: auto;
    color: var(--dim);
    font-size: 0.75rem;
  }
  .item.on,
  .item:hover {
    background: var(--accent-dim);
  }
</style>
