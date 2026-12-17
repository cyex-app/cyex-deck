<!-- V116-15 The inner edge of a tab bar down the left or right side: drag to set its width
     (unlocked tabs only), double-click or Enter to go back to the default. The grip is the
     panel dividers' (PanelLayout): an 8 px hit area with a 2 px line on hover. -->
<script lang="ts">
  import { onDestroy } from 'svelte';

  import { draggedWidth, keyedWidth, SIDE_MIN, sideMax } from './sideWidth';

  interface Props {
    side: 'left' | 'right';
    /** The bar's width now, as drawn. */
    current: () => number;
    /** The window's width. */
    win: number;
    /** While dragging: every new width. */
    onlive: (w: number) => void;
    /** Let go (or a key): the width to keep. */
    oncommit: (w: number) => void;
    onreset: () => void;
  }

  let { side, current, win, onlive, oncommit, onreset }: Props = $props();

  let teardown: (() => void) | null = null;
  onDestroy(() => teardown?.());

  function down(e: PointerEvent) {
    if (e.button !== 0) return;
    e.preventDefault();
    const [x0, start] = [e.clientX, current()];
    let moving = false;
    let last = start;
    const move = (ev: PointerEvent) => {
      if (!moving) {
        if (Math.abs(ev.clientX - x0) < 3) return;
        moving = true;
        document.body.classList.add('side-resize');
      }
      last = draggedWidth(side, start, ev.clientX - x0, win);
      onlive(last);
    };
    const stop = () => {
      removeEventListener('pointermove', move);
      removeEventListener('pointerup', up);
      removeEventListener('pointercancel', up);
      removeEventListener('blur', up);
      document.body.classList.remove('side-resize');
      teardown = null;
    };
    const up = () => {
      stop();
      if (moving) oncommit(last);
    };
    teardown?.();
    teardown = stop;
    addEventListener('pointermove', move);
    addEventListener('pointerup', up);
    addEventListener('pointercancel', up);
    addEventListener('blur', up);
  }

  function key(e: KeyboardEvent) {
    if (e.key === 'Enter') {
      e.preventDefault();
      onreset();
      return;
    }
    const w = keyedWidth(side, e.key, current(), win, e.shiftKey);
    if (w === null) return;
    e.preventDefault();
    oncommit(w);
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
  class="grip {side}"
  role="separator"
  aria-orientation="vertical"
  aria-label="Tab bar width"
  aria-valuemin={SIDE_MIN}
  aria-valuemax={sideMax(win)}
  aria-valuenow={Math.round(current())}
  tabindex="0"
  data-side-grip
  onpointerdown={down}
  ondblclick={onreset}
  onkeydown={key}
></div>

<style>
  .grip {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 8px;
    z-index: 3;
    cursor: col-resize;
    outline: none;
  }
  /* Centred on the bar's border line. */
  .grip.left {
    right: -4px;
  }
  .grip.right {
    left: -4px;
  }
  .grip::after {
    content: '';
    position: absolute;
    inset: 0 auto 0 calc(50% - 1px);
    width: 2px;
    transition: background var(--fast);
  }
  .grip:hover::after,
  .grip:focus-visible::after {
    background: var(--accent-border);
  }
  :global(body.side-resize),
  :global(body.side-resize *) {
    cursor: col-resize !important;
    user-select: none;
  }
  :global(body.side-resize iframe),
  :global(body.side-resize webview) {
    pointer-events: none;
  }
</style>
