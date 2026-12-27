<!-- Modal dialog over the window. Escape, the x or a click outside closes it. Focus starts on the
     first field (or `data-autofocus`, or the primary button), Tab stays inside, and focus goes
     back to what opened it on close. -->
<script lang="ts">
  import type { Snippet } from 'svelte';

  import { frosted } from '../design/glass';
  import { layer } from '../lib/escape';
  import { firstField, focusScope } from '../lib/focusScope';
  import { earlyEnter, enterKey } from '../lib/keys';
  import IconButton from './IconButton.svelte';

  interface Props {
    title: string;
    width?: number;
    /** V1051-05 Fixed near the top, so a body that grows doesn't move the title. */
    top?: boolean;
    onclose: () => void;
    /** Busy: Escape, the × and a click outside don't close it. */
    locked?: boolean;
    /** Enter anywhere but a button, link, list or multi-line field does the primary action. */
    onsubmit?: () => void;
    children: Snippet;
    footer?: Snippet;
    /** V110-N12 False: closing leaves focus where it is instead of back on the opener. Read at close. */
    restore?: boolean;
    /** V112-30 Fills the nearest positioned parent (one chat) instead of the window, and only a button or Escape closes it. */
    within?: boolean;
  }

  let { title, width = 420, top = false, onclose, locked = false, onsubmit, children, footer, restore = true, within = false }: Props = $props();

  let box = $state<HTMLElement>();

  // V110-F84 The Enter that opened the dialog, still held, doesn't confirm it (plugin permissions, 7TV consent).
  const opened = performance.now();
  function early(e: KeyboardEvent) {
    if (!earlyEnter(e, opened, performance.now())) return;
    e.preventDefault();
    e.stopPropagation();
  }

  function dismiss() {
    if (!locked) onclose();
  }

  function enter(e: KeyboardEvent) {
    if (!enterKey(e) || !onsubmit || e.defaultPrevented || e.ctrlKey || e.altKey || e.metaKey) return;
    if ((e.target as HTMLElement).closest('button, a, textarea, select, [role="listbox"], [role="combobox"], [role="spinbutton"], [contenteditable="true"]')) return;
    e.preventDefault();
    onsubmit();
  }

  $effect(() => {
    if (!box) return;
    // A dialog without fields still takes focus, so Enter and typing don't reach the chat box behind it.
    const release = focusScope(box, {
      trap: true,
      initial: firstField,
      get restore() {
        return restore;
      },
    });
    const off = layer('dialog', dismiss);
    return () => {
      off();
      release();
    };
  });
</script>

<svelte:window onkeydowncapture={early} />

<!-- The backdrop only catches outside clicks; Escape is handled above. -->
<!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
<div class="backdrop" data-veil class:top class:within onmousedown={(e) => !within && e.target === e.currentTarget && dismiss()}>
  <div class="dialog" data-frost="veil" use:frosted={'veil'} role="dialog" aria-modal="true" aria-label={title} tabindex="-1" bind:this={box} style:width="{width}px" onkeydown={enter}>
    <header>
      <h2>{title}</h2>
      <IconButton icon="x" label="Close" size={15} disabled={locked} onclick={dismiss} />
    </header>
    <div class="body" class:end={!footer}>{@render children()}</div>
    {#if footer}<footer>{@render footer()}</footer>{/if}
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: var(--z-dialog);
    display: grid;
    /* V105-16: centered in the window. Fixed tracks, so max-width/height below hold the
       dialog inside the window and a tall body scrolls instead of running off it. */
    grid-template: minmax(0, 1fr) / minmax(0, 1fr);
    place-items: center;
    padding: 12px;
    background: var(--veil);
    animation: veil var(--fast) ease-out;
  }
  .backdrop.within {
    position: absolute;
  }
  .backdrop.top {
    align-items: start;
    padding-top: min(14vh, 96px);
  }
  .dialog {
    position: relative;
    max-width: 100%;
    max-height: 100%;
    /* V110-F91 Moves, so --ease; the backdrop fade stays ease-out. */
    animation: pane-pop var(--fast) var(--ease);
    display: flex;
    flex-direction: column;
    background: var(--elevated);
    border: 1px solid var(--border-strong);
    border-radius: var(--r-dialog);
    box-shadow: var(--shadow-dialog);
  }
  /* Only the dialog box itself; what's inside keeps its ring. */
  .dialog:focus {
    outline: none;
  }
  header,
  footer {
    flex: none;
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 10px 8px 4px 16px;
  }
  /* V116-SG A long title (a channel name) cuts instead of running out of the box. */
  h2 {
    min-width: 0;
    margin: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .body {
    min-height: 0;
    padding: 8px 16px 14px;
    overflow-y: auto;
  }
  /* V119-30 Without a footer the text scrolls clear of the pane's bent edge. */
  :global(:root[data-panes]) .body.end {
    margin-bottom: 14px;
    padding-bottom: 2px;
  }
  footer {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding: 12px 16px;
    border-top: 1px solid var(--border);
  }
  @media (prefers-reduced-motion: reduce) {
    .backdrop,
    .dialog {
      animation: none;
    }
  }
</style>
