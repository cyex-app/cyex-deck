<!-- One settings line: label and optional hint on the left, control on the right. -->
<script lang="ts">
  import type { Snippet } from 'svelte';

  import { has, type PlatformFlag } from '../lib/platform';

  interface Props {
    label: string;
    hint?: string;
    /** Puts the control under the label instead of beside it. For wide content (a grid, a draggable list). */
    stacked?: boolean;
    /** V117-10 An input, or an input and its button: on the right like every other control. What it
     *  makes (chips, a list of results, a note) goes under it, lined up with it. */
    below?: Snippet;
    /** V119-24 The control keeps its one line: with too little room beside the text it goes under it. */
    whole?: boolean;
    /** V103-13 Registry ids of what it changes, space-separated: settings search jumps here. */
    setting?: string;
    /** L4 Hidden (not greyed out) on a system without this feature. */
    needs?: PlatformFlag;
    children: Snippet;
  }

  let { label, hint, stacked = false, setting, needs, below, whole = false, children }: Props = $props();
</script>

{#if has(needs)}
  <div class="row" class:stacked class:whole data-setting={setting}>
    <div class="text">
      <span class="title">{label}</span>
      {#if hint}<span class="hint">{hint}</span>{/if}
    </div>
    {#if below}
      <div class="side">
        <div class="control">{@render children()}</div>
        <div class="below">{@render below()}</div>
      </div>
    {:else}
      <div class="control">{@render children()}</div>
    {/if}
  </div>
{/if}

<style>
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 24px;
    padding: 11px 0;
    border-bottom: 1px solid var(--border);
  }
  .row.stacked {
    flex-direction: column;
    align-items: stretch;
    gap: 10px;
  }
  .row.whole {
    flex-wrap: wrap;
    row-gap: 10px;
  }
  .whole > .text {
    flex: 1 1 180px;
  }
  .whole > .control {
    flex: none;
  }
  .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  /* V117-10 A row with a text field gives the field way first: the label keeps some room. */
  .row:has(> .control > :global(.field), > .control > :global(form), > .control > :global(.pair), > .control > :global(.replies)) > .text {
    min-width: min(35%, 140px);
  }
  .row:has(> .control > :global(.field), > .control > :global(form), > .control > :global(.pair), > .control > :global(.replies)) > .control {
    min-width: 0;
  }
  .title {
    font-weight: 600;
    /* t5 A long name with no spaces (an imported layout) wraps instead of pushing the buttons off. */
    overflow-wrap: anywhere;
  }
  .hint {
    font-size: var(--text-hint);
    color: var(--dim);
  }
  .control {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  /* V117-10 The control column of a row with something under it. */
  .side {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 8px;
    flex: 0 1 auto;
    min-width: 0;
    max-width: 65%;
  }
  .side > .control {
    max-width: 100%;
    justify-content: flex-end;
  }
  .side > .control:not(:has(*)) {
    display: none;
  }
  .below {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 4px;
    max-width: 100%;
  }
  .below:not(:has(*)) {
    display: none;
  }
  /* V117-10 A button next to a field is as tall as the field (30 px), whatever size it is elsewhere. */
  .control :global(.btn:not(.link)) {
    height: 30px;
  }
  .stacked .control {
    justify-content: flex-start;
  }
</style>
