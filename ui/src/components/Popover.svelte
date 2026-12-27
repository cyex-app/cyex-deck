<!-- Dropdown under (or above) its trigger. Put it next to the trigger inside a
     wrapper; clicks outside that wrapper and Escape close it. Flips to the other side and
     stays inside the window when there's no room (V101-04); fixed to the window, so a
     scrolling or clipped panel around it can't cut it off, and shorter when even that
     isn't enough (V102-03).
     Focus moves in on open and back to the trigger on close. `role="menu"` when the content
     is a list of actions: arrows, Home and End move through its buttons. Otherwise it's a
     non-modal dialog and Tab moves through it. -->
<script lang="ts">
  import type { Snippet } from 'svelte';

  import { layer } from '../lib/escape';
  import { focusScope, tabbables } from '../lib/focusScope';
  import { byKeyboard } from '../lib/motion';
  import { floating } from '../lib/place';
  import { glass } from '../design/glass';
  import { matchTyped, moveFor } from './select.ts';

  interface Props {
    open: boolean;
    // captions-ui Opt in only for anchors inside clipped player stacking contexts.
    portalAnchor?: HTMLElement;
    align?: 'start' | 'end';
    side?: 'below' | 'above';
    role?: 'menu' | 'dialog';
    /** No padding: the content brings its own edges (a pinned header, a scroll area). */
    flush?: boolean;
    /** What screen readers call it, e.g. "Notifications". */
    label?: string;
    /** P6 false: opened by the app, not by you; the focus stays where it is (Escape still closes). */
    focus?: boolean;
    children: Snippet;
  }

  let { open = $bindable(), portalAnchor, align = 'end', side = 'below', role = 'dialog', flush = false, label, focus = true, children }: Props = $props();

  // captions-ui Keep shared placement, focus and dismissal tied to the original control.
  function portal(node: HTMLElement) {
    if (!portalAnchor) return;
    const move = () => (document.fullscreenElement ?? document.body).appendChild(node);
    move();
    document.addEventListener('fullscreenchange',move);
    return { destroy() {
      document.removeEventListener('fullscreenchange',move);
      node.remove();
    }};
  }

  let box = $state<HTMLElement>();
  /** V108-F55 Opened from the keyboard (or by the app): there at once, no scale-in. */
  let keyed = $state(false);
  $effect.pre(() => {
    if (open) keyed = !focus || byKeyboard();
  });
  let typed = '';
  let typedAt = 0;

  const ITEMS = '[role^="menuitem"]:not([aria-disabled="true"]), button:not(:disabled)';

  function items(): HTMLElement[] {
    return [...(box?.querySelectorAll<HTMLElement>(ITEMS) ?? [])].filter((el) => el.getClientRects().length > 0);
  }

  $effect(() => {
    if (!open || !box) return;
    const node = box;
    const wrapper = portalAnchor ?? node.parentElement; // captions-ui
    // V8 Opened by mouse, a panel takes focus itself (no ring on its first tab); a text field
    // still gets it, and the keyboard goes to the first stop.
    const byKey = document.activeElement?.matches(':focus-visible') ?? false;
    const release = !focus ? () => {} : focusScope(node, {
      initial: () => {
        // A menu with a checked choice opens on it, so the keyboard starts where you are.
        if (role === 'menu') return items().find((el) => el.getAttribute('aria-checked') === 'true') ?? items()[0];
        const first = tabbables(node)[0];
        return byKey || first?.matches('input, textarea, select, [role="combobox"]') ? first : node;
      },
    });
    const off = layer(role === 'menu' ? 'menu' : 'popover', () => (open = false));
    // The shared menu, opened from inside, counts as inside.
    const onDown = (e: MouseEvent) => {
      const t = e.target as Element;
      if (!node.contains(t) && !wrapper?.contains(t) && !t.closest?.('[data-shared-menu]')) open = false;
    };
    // c-2 Leaving the window keeps a typed name (a `data-draft` field, e.g. the picker's rename bar).
    const onBlur = () => {
      if (!node.querySelector('[data-draft]')) open = false;
    };
    addEventListener('mousedown', onDown, true);
    addEventListener('blur', onBlur);
    // Drawn on top of everything: once the keyboard opened something else (Ctrl+, for Settings), it makes way.
    const onAway = (e: FocusEvent) => {
      const t = e.target;
      if (t instanceof Element && !node.contains(t) && !wrapper?.contains(t) && !t.closest('[data-shared-menu]')) open = false;
    };
    if (portalAnchor) document.addEventListener('focusin', onAway);
    return () => {
      off();
      release();
      removeEventListener('mousedown', onDown, true);
      removeEventListener('blur', onBlur);
      document.removeEventListener('focusin', onAway);
    };
  });

  function onkeydown(e: KeyboardEvent) {
    if (role !== 'menu' || e.ctrlKey || e.altKey || e.metaKey) return;
    const list = items();
    const at = list.indexOf(document.activeElement as HTMLElement);
    // V108-F55 Tab leaves a menu: it closes and the focus goes back to its button.
    if (e.key === 'Tab') {
      e.preventDefault();
      open = false;
      return;
    }
    // V108-F55 Type-ahead, as in the shared menu, when the focus isn't in a text field.
    if (e.key.length === 1 && e.key !== ' ' && !(e.target instanceof HTMLInputElement)) {
      const now = Date.now();
      typed = now - typedAt < 700 ? typed + e.key : e.key;
      typedAt = now;
      const hit = matchTyped(list.map((el) => ({ value: '', label: el.textContent?.trim() ?? '' })), typed, at);
      if (hit >= 0) {
        e.preventDefault();
        list[hit].focus();
      }
      return;
    }
    const to = at < 0 && (e.key === 'ArrowDown' || e.key === 'ArrowUp')
      ? (e.key === 'ArrowDown' ? 0 : list.length - 1)
      : moveFor(e.key, at, list.length);
    if (to === null || to < 0) return;
    e.preventDefault();
    list[to]?.focus();
  }
</script>

{#if open}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
    class="popover"
    class:flush
    class:float-in={!keyed}
    bind:this={box}
    use:portal
    use:glass={{ self: false }}
    use:floating={{ anchor: portalAnchor ?? box?.parentElement, side, align }}
    {role}
    aria-label={label}
    tabindex="-1"
    {onkeydown}
  >
    {@render children()}
  </div>
{/if}

<style>
  .popover {
    position: fixed;
    z-index: var(--z-popover);
    display: flex;
    flex-direction: column;
    min-width: 220px;
    padding: 4px;
    border: 1px solid var(--border-strong);
    border-radius: var(--r-surface);
    box-shadow: var(--shadow-pop);
  }
  /* V119-12 The ground is a layer of its own: a blur on the box itself would make it the frame of the
     dropdowns inside (position: fixed), and they'd open in the wrong place. */
  .popover:not([data-lens])::before {
    content: '';
    position: absolute;
    inset: 0;
    z-index: -1;
    background: var(--menu-bg);
    backdrop-filter: var(--menu-blur);
    border-radius: inherit;
  }
  .flush {
    padding: 0;
  }
  .popover:focus {
    outline: none;
  }
  /* Shorter content scrolls inside instead of the whole box. */
  .popover > :global(*) {
    min-height: 0;
  }
</style>
