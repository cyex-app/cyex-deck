<script lang="ts" generics="T extends string | number">
  import { radioKey } from './select';
  import { tooltip } from './tooltip.svelte';

  interface Props {
    /** V112-23 `off`: shown but not pickable, with `tip` (e.g. "Coming soon") on hover.
     *  V119-24 `pics`: pictures shown instead of the label, which is then the name and the tooltip. */
    options: readonly { value: T; label: string; off?: boolean; tip?: string; tag?: string; cornerPreview?: 'sharp' | 'rounded'; pics?: readonly string[] }[];
    value: T;
    label: string;
    onchange: (value: T) => void;
    /** A neutral filled state instead of the accent tint. */
    neutral?: boolean;
    /** Wrap onto a second line instead of scrolling sideways. */
    wrap?: boolean;
    /** V116-SG13 One row across the full width, every option the same width. */
    fill?: boolean;
  }

  let { options, value, label, onchange, neutral = false, wrap = false, fill = false }: Props = $props();

  // Roving tabindex: one tab stop (the picked option); arrows move and pick.
  const current = $derived(Math.max(options.findIndex((o) => o.value === value), 0));
  let group = $state<HTMLElement>();

  function onkeydown(e: KeyboardEvent) {
    const to = radioKey(e, current, options.length);
    if (to === null) return;
    e.preventDefault();
    if (options[to].off) return;
    onchange(options[to].value);
    (group?.children[to] as HTMLElement | undefined)?.focus();
  }
</script>

<!-- svelte-ignore a11y_interactive_supports_focus (the radios inside hold the tab stop) -->
<div class="seg" class:neutral class:wrap class:fill role="radiogroup" aria-label={label} bind:this={group} {onkeydown}>
  {#each options as option, i (option.value)}
    <button
      role="radio"
      aria-checked={value === option.value}
      tabindex={i === current ? 0 : -1}
      class:on={value === option.value}
      class:off={option.off}
      class:tagged={!!option.tag || !!option.cornerPreview}
      aria-label={option.pics ? option.label : undefined}
      aria-disabled={option.off || undefined}
      onclick={() => !option.off && onchange(option.value)}
      use:tooltip={{ label: option.tip ?? option.label, when: () => !!option.tip || !!option.pics }}
    >
      {#if option.cornerPreview}<span class="sample" class:soft={option.cornerPreview === 'rounded'} aria-hidden="true"></span>{/if}
      {#if option.pics}<span class="pics">{#each option.pics as src (src)}<img {src} alt="" width="16" height="16" draggable="false" />{/each}</span>{:else}<span class="cap-text">{option.label}</span>{/if}{#if option.tag}<span class="tag cap-text">{option.tag}</span>{/if}
    </button>
  {/each}
</div>

<style>
  /* C9 Always one line; the label beside it gives way. */
  .seg {
    display: inline-flex;
    flex-wrap: nowrap;
    max-width: 100%;
    /* Narrower than its options: scroll sideways rather than clip. */
    min-width: 0;
    overflow-x: auto;
    scrollbar-width: none;
    padding: 2px;
    gap: 2px;
    background: var(--surface);
    border: 1px solid var(--border-strong);
    border-radius: var(--r-control);
  }
  /* L28 Older WebKit has no scrollbar-width. */
  @supports not (scrollbar-width: none) {
    .seg::-webkit-scrollbar {
      display: none;
    }
  }
  .seg.wrap {
    flex-wrap: wrap;
    overflow: visible;
  }
  .seg.fill {
    display: flex;
    width: 100%;
  }
  .fill button {
    flex: 1 1 0;
    min-width: 0;
    padding: 0 6px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  /* The label and its tag side by side (.cap-text is a block). */
  button.tagged {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
  }
  .fill button.tagged {
    display: flex;
  }
  .pics {
    display: flex;
    gap: 4px;
  }
  .pics img {
    flex: none;
  }
  .sample {
    width: 14px;
    height: 12px;
    box-sizing: border-box;
    flex: none;
    border: 1px solid currentColor;
    border-radius: var(--r-preview-sharp);
  }
  .sample.soft {
    border-radius: var(--r-preview-soft);
  }
  .tag {
    color: var(--dim);
    font-size: 0.72rem;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  button.on .tag {
    color: inherit;
  }
  button {
    height: 24px;
    padding: 0 10px;
    background: none;
    border: 0;
    border-radius: var(--r-inner);
    color: var(--muted);
    font-size: 0.8rem;
    font-weight: 600;
    white-space: nowrap;
    transition:
      background var(--fast),
      box-shadow var(--fast),
      color var(--fast);
  }
  button:hover {
    color: var(--text);
  }
  /* V110-F91 Press feedback, at once; wins over .on. */
  button:active:not(:disabled) {
    opacity: 0.6;
    transition: none;
  }
  button.off,
  button.off:hover {
    color: var(--dim);
    cursor: default;
  }
  button.off:active {
    opacity: 1;
  }
  button.on {
    background: var(--accent-dim);
    color: var(--accent-text);
  }
  .neutral button.on {
    background: var(--surface-hover);
    color: var(--text);
  }
  /* V107-H18 The pale wash vanishes on light: a grey track. V118-20 The pick is a solid dark grey
     (Mono dark's), no ring: a pick is never marked with an edge (user, 2026/12/23). */
  :global(:root[data-theme='light']) .seg {
    background: var(--neutral-chip);
  }
  :global(:root[data-theme='light']) button.on,
  :global(:root[data-theme='light']) .neutral button.on {
    background: var(--pick);
    box-shadow: none;
    color: var(--pick-text);
  }
  /* F9 More contrast asked for: the track and the pick get solid borders. */
  @media (prefers-contrast: more) {
    .seg {
      border-color: var(--text);
    }
    button.on,
    .neutral button.on,
    :global(:root[data-theme='light']) button.on,
    :global(:root[data-theme='light']) .neutral button.on {
      box-shadow: 0 0 0 1px var(--text);
    }
  }
  /* Forced colours: the pick is a Highlight block with HighlightText. */
  @media (forced-colors: active) {
    .seg {
      background: Canvas;
      border-color: ButtonText;
    }
    button.on,
    .neutral button.on,
    :global(:root[data-theme='light']) button.on,
    :global(:root[data-theme='light']) .neutral button.on {
      background: Highlight;
      box-shadow: none;
      color: HighlightText;
      /* Our own system colours, so no black text backplate covers the label. */
      forced-color-adjust: none;
    }
    button.on :global(*) {
      color: inherit;
      forced-color-adjust: none;
    }
  }
</style>
