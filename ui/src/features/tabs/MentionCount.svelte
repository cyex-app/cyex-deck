<!-- V107-Mr Unseen mentions on a tab, a folded group or a switcher row: an accent dot and
     the count, calm (no blinking). Accent text, which Rust keeps readable on the page.
     V116-03 `corner`: a badge over the top right corner that takes no room, so a tab in a
     horizontal bar keeps its width and nothing wraps to a new row (the Global mentions badge's look). -->
<script lang="ts">
  import { formatNumber } from '../../lib/format';

  let { count, corner = false }: { count: number; corner?: boolean } = $props();

  const shown = $derived(count > 99 ? '99+' : count > 0 ? formatNumber(count) : '');
</script>

<span class="ping" class:corner class:empty={!shown} aria-hidden="true">{shown}</span>
<span class="sr-only">, {count === 1 ? '1 mention' : count > 1 ? `${formatNumber(count)} mentions` : 'mentioned'}</span>

<style>
  .ping {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    flex: none;
    font-size: 11px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    line-height: 1;
    color: var(--hl-mention);
  }
  .ping:not(.corner)::before {
    content: '';
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: currentColor;
  }
  /* Out of the layout, in the row gap above the pill (`--corner-top`), inside its right edge:
     clear of the close button's glyph and of the live dot on the left. */
  .corner {
    position: absolute;
    top: var(--corner-top, 0px);
    right: var(--corner-right, 1px);
    z-index: 1;
    justify-content: center;
    min-width: 12px;
    height: 12px;
    padding: 0 3px;
    border-radius: var(--radius-pill);
    background: var(--hl-mention);
    color: var(--accent-ink);
    font-size: 9px;
    line-height: 12px;
    box-shadow: 0 0 0 1.5px var(--bg);
    pointer-events: none;
    animation: ping-in var(--fast) var(--ease, ease-out);
  }
  /* A mention without a number yet: a dot. */
  .corner.empty {
    min-width: 8px;
    height: 8px;
    padding: 0;
  }
  @keyframes ping-in {
    from {
      opacity: 0;
      scale: 0.6;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .corner {
      animation: none;
    }
  }
  @media (forced-colors: active) {
    .corner {
      forced-color-adjust: none;
      background: Highlight;
      color: HighlightText;
      box-shadow: 0 0 0 1px Canvas;
    }
  }
</style>
