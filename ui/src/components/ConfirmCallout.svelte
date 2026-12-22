<!-- V107-P4 A second click for something everyone sees (unpin, delete): a small red box
     hanging under the button it confirms, its notch on the button. Click or Enter does it;
     it goes away after 3 s, on Escape or a click elsewhere. Drawn over the page, so nothing
     moves. V108-C21 A bubble, not a box under the button: it sits clear of the control (the
     notch on the press point), so a second click on the same spot never confirms; the pointer
     has to move onto it. The 3 s waits while the pointer is on it. V107-P5 `over` hangs it over a menu item instead; the menu keeps the timer,
     the keys and the focus (menuConfirm.ts). -->
<script lang="ts">
  import { untrack } from 'svelte';

  import { layer } from '../lib/escape';
  import { bubbleAt, calloutAbove, CONFIRM_MS, expiry } from './confirmCallout';

  interface Props {
    /** The button it hangs from. */
    anchor: HTMLElement;
    /** e.g. "Click to delete". */
    label: string;
    onconfirm: () => void;
    /** Timed out, Escape or a click elsewhere. */
    ondismiss: () => void;
    /** V107-P5 Over a menu item, run by the menu: no timer, keys or focus of its own. */
    over?: boolean;
    /** V108-C21 The press point's x, so the notch points at where it was clicked. */
    pressX?: number;
    /** V108-C21 Over mode: the pointer is on / left the bubble (the menu holds the timer). */
    onhold?: (on: boolean) => void;
  }

  let { anchor, label, onconfirm, ondismiss, over = false, pressX, onhold }: Props = $props();

  let box = $state<HTMLButtonElement>();
  let timer: ReturnType<typeof expiry> | undefined;

  function hold(on: boolean) {
    if (over) onhold?.(on);
    else if (on) timer?.pause();
    else timer?.resume();
  }
  let at = $state({ left: -9999, top: -9999, notch: 0, below: true });

  /** Over everything, so the banner's clipping doesn't cut it off; inside a fullscreen
   *  player when there is one, or it wouldn't show. */
  function toBody(node: HTMLElement) {
    (document.fullscreenElement ?? document.body).appendChild(node);
    return { destroy: () => node.remove() };
  }

  function place() {
    if (!box) return;
    const r = anchor.getBoundingClientRect();
    at = over
      ? calloutAbove(r, box.offsetWidth, box.offsetHeight, innerWidth)
      : bubbleAt(r, box.offsetWidth, box.offsetHeight, innerWidth, innerHeight, 6, pressX);
  }

  // Once, when it shows: a parent redraw doesn't restart the 3 s.
  $effect(() => {
    if (box) return untrack(over ? follow : start);
  });

  /** Over a menu item: stays on it while the menu scrolls. */
  function follow() {
    place();
    addEventListener('scroll', place, true);
    addEventListener('resize', place);
    return () => {
      removeEventListener('scroll', place, true);
      removeEventListener('resize', place);
    };
  }

  function start() {
    place();
    timer = expiry(ondismiss, CONFIRM_MS);
    const off = layer('popover', ondismiss);
    // After the menu has handed focus back to its button.
    const raf = requestAnimationFrame(() => box?.focus({ preventScroll: true }));
    // V108-F36 A press on the button itself leaves the bubble up; its click then closes it
    // (the caller's own click handler would only open it again).
    const down = (e: MouseEvent) => {
      const t = e.target as Node;
      if (!box?.contains(t) && !anchor.contains(t)) ondismiss();
    };
    const again = (e: MouseEvent) => {
      if (!anchor.contains(e.target as Node)) return;
      e.stopPropagation();
      e.preventDefault();
      ondismiss();
    };
    addEventListener('mousedown', down, true);
    addEventListener('click', again, true);
    addEventListener('resize', place);
    addEventListener('scroll', place, true);
    addEventListener('blur', ondismiss);
    return () => {
      timer?.cancel();
      timer = undefined;
      removeEventListener('scroll', place, true);
      off();
      cancelAnimationFrame(raf);
      removeEventListener('mousedown', down, true);
      removeEventListener('click', again, true);
      removeEventListener('resize', place);
      removeEventListener('blur', ondismiss);
    };
  }
</script>

<button
  class="callout"
  data-layer
  type="button"
  class:over
  class:up={!at.below}
  data-menu-confirm={over ? '' : undefined}
  tabindex={over ? -1 : undefined}
  bind:this={box}
  use:toBody
  style="left:{at.left}px;top:{at.top}px;--notch:{at.notch}px"
  onmousedown={(e) => over && e.preventDefault()}
  onpointerenter={() => hold(true)}
  onpointerleave={() => hold(false)}
  onclick={onconfirm}
>
  {label}
</button>

<style>
  .callout {
    position: fixed;
    z-index: var(--z-tooltip);
    height: 24px;
    padding: 0 9px;
    background: var(--danger-solid);
    border: 0;
    border-radius: var(--r-control);
    box-shadow: var(--shadow-pop);
    color: var(--on-solid);
    font-size: var(--text-hint);
    font-weight: 600;
    white-space: nowrap;
    cursor: pointer;
    /* Grows out of the notch. */
    transform-origin: var(--notch) 0;
    animation: bubble-in var(--fast) var(--ease);
  }
  .callout.up {
    transform-origin: var(--notch) 100%;
  }
  @keyframes bubble-in {
    from {
      opacity: 0;
      transform: scale(0.92);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .callout {
      animation: none;
    }
  }
  /* The notch: a small triangle on the button's middle. */
  .callout::before {
    content: "";
    position: absolute;
    top: -5px;
    left: calc(var(--notch) - 5px);
    border: 5px solid transparent;
    border-top: 0;
    border-bottom-color: var(--danger-solid);
  }
  /* V107-P5 Over a menu item: above the menu, the notch at the bottom pointing down. */
  .callout.over {
    z-index: calc(var(--z-menu) + 1);
  }
  .callout.up::before {
    top: auto;
    bottom: -5px;
    border-top: 5px solid var(--danger-solid);
    border-bottom: 0;
  }
  .callout:hover {
    filter: brightness(1.08);
  }
  .callout:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: 2px;
  }
</style>
