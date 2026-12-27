<!-- C6 The list of suggestions above the message box, as wide as it; below it or shorter
     when there's no room above (V102-03). V118-92 A long one shows its first rows and "+N more",
     without a scrollbar. Going past them (or a click there) opens the rest at the same height. -->
<script lang="ts">
  import { frosted } from '../../design/glass';
  import { scrollBehavior } from '../../lib/motion';
  import { density } from '../../lib/density.svelte';
  import { formatNumber } from '../../lib/format';
  import { floating } from '../../lib/place';
  import EmojiImg from './EmojiImg.svelte';
  import { settings } from '../../lib/settings.svelte';
  import { SHOWN } from './suggestions';
  import type { Item } from './suggestions';
  import { emoteImg } from './urls';
  import { scrollWithin } from '../../lib/scrollWithin';

  interface Props {
    /** V110-F86 The list's id; its rows are `<id>-<n>` (the box points at the active one). */
    id: string;
    items: Item[];
    index: number;
    /** V118-92 All rows, not only the first ones. */
    open: boolean;
    onopen: () => void;
    onpick: (i: number) => void;
    /** The message box's row. */
    anchor: HTMLElement | undefined;
  }

  let { id, items, index, open, onopen, onpick, anchor }: Props = $props();

  const theme = $derived(settings.v.appearance.theme);
  let box = $state<HTMLElement>();
  const rest = $derived(open ? 0 : Math.max(0, items.length - SHOWN));

  /** Rows are drawn as you get near them. */
  const PAGE = 24;
  let reach = $state(PAGE);
  const drawn = $derived(items.slice(0, open ? Math.max(reach, index + 9) : SHOWN));
  function grow() {
    if (!box || !open || reach >= items.length) return;
    if (box.scrollHeight - box.scrollTop - box.clientHeight < 200) reach = drawn.length + PAGE;
  }

  // Going past the visible rows keeps the active one in view.
  $effect(() => {
    void index;
    const on = box?.querySelector<HTMLElement>('[aria-selected="true"]');
    if (on) scrollWithin(on, 'nearest', scrollBehavior(), 'y');
  });
</script>

<div {id} class="suggest" data-frost="self" use:frosted class:more={rest > 0} bind:this={box} onscroll={grow} role="listbox" use:floating={{ anchor, side: 'above', gap: 4, matchWidth: true }}>
  {#each drawn as item, i (item.value)}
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
      <span class="word">{item.label}</span>
      {#if item.hint}<span class="hint">{item.hint}</span>{/if}
    </button>
  {/each}
  {#if rest > 0}
    <button
      class="rest"
      tabindex="-1"
      onmousedown={(e) => {
        e.preventDefault();
        onopen();
      }}>+{formatNumber(rest)} more</button
    >
  {/if}
</div>

<style>
  /* Eight rows of 30 px and the "+N more" line; the opened list keeps that height. */
  .suggest {
    position: fixed;
    z-index: var(--z-popover);
    box-sizing: border-box;
    max-height: 274px;
    overflow-y: auto;
    padding: 4px;
    background: var(--menu-bg);
    backdrop-filter: var(--menu-blur);
    border: 1px solid var(--border-strong);
    border-radius: var(--r-surface);
    box-shadow: var(--shadow-pop);
  }
  .suggest.more {
    overflow-y: hidden;
  }
  .rest {
    display: block;
    width: 100%;
    height: 25px;
    padding: 0 8px;
    background: none;
    border: 0;
    border-radius: var(--r-inner-3);
    color: var(--dim);
    font-size: 0.75rem;
    text-align: left;
    white-space: nowrap;
  }
  .rest:hover {
    background: var(--row-hover);
    color: var(--text);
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
  .word {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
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
  .item:hover {
    background: var(--row-hover);
  }
  .item.on {
    background: var(--accent-dim);
  }
</style>
