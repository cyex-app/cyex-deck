<!-- V103-06 One panel's frame in the mod view and the stream manager: a title bar (dragged
     while the layout is unlocked, with a close button then; V107-R29 a faint pop-out button, full on hover
     where the layout allows it), optional tools on the right,
     then the body, which scrolls. `flush` drops the body's padding, for lists. -->
<script lang="ts">
  import type { Snippet } from 'svelte';

  import { moreBelow } from '../lib/moreBelow';
  import { quietScroll } from '../lib/quietScroll';
  import { grabFrom, usePanel } from './panel';
  import Icon from './Icon.svelte';
  import IconButton from './IconButton.svelte';
  import { tooltip } from './tooltip.svelte';

  interface Props {
    title: string;
    tools?: Snippet;
    flush?: boolean;
    /** V109-F85 Fixed under the scrolling body (a form's start button); renders nothing when empty. */
    foot?: Snippet;
    children: Snippet;
  }

  let { title, tools, flush = false, foot, children }: Props = $props();

  const panel = usePanel();
  const ctl = $derived(panel?.());
  const grab = $derived(grabFrom(ctl?.grab));
  /** V108-F58 C1 More content under the bottom edge: a fade says so. */
  let more = $state(false);
</script>

<section class="card">
  {#if !ctl?.bare || tools}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <header class:grab={!!grab} class:slim={ctl?.slim} onpointerdown={grab}>
    {#if ctl?.bare}<span class="room"></span>{:else}<h3>{title}</h3>{/if}
    {#if tools}<div class="tools">{@render tools()}</div>{/if}
    {#if ctl?.popout}
      <span class="out" class:shown={ctl.quick}><IconButton icon="popout" label="Pop out {title}" hint="Opens it in its own window." size={13} onclick={ctl.popout} /></span>
    {/if}
    {#if ctl?.close && ctl.slim}
      <button class="round-x" aria-label="Close {title}" use:tooltip={{ label: 'Close' }} onclick={ctl.close}><Icon name="x" size={10} /></button>
    {:else if ctl?.close}
      <IconButton icon="x" label="Close {title}" size={14} onclick={ctl.close} />
    {/if}
  </header>
  {/if}
  <div class="scroller">
    <div class="body" class:flush use:quietScroll use:moreBelow={(m) => (more = m)}>{@render children()}</div>
    <div class="fade" class:on={more} aria-hidden="true"></div>
  </div>
  {#if foot}<div class="pfoot">{@render foot()}</div>{/if}
</section>

<style>
  .card {
    position: relative;
    flex: 1;
    container-type: inline-size;
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--r-surface);
    overflow: hidden;
  }
  header {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    min-height: 34px;
    padding: 4px 6px 4px 10px;
    border-bottom: 1px solid var(--border);
  }
  header.grab {
    cursor: grab;
  }
  /* V107-R29 Faint until the header is hovered or reached by keyboard (always visible, the
     user's pick, so it's easy to find and leaves no gap). */
  .out {
    display: flex;
    opacity: 0.4;
    transition: opacity var(--fast);
  }
  header:hover .out,
  .out.shown,
  .out:focus-within {
    opacity: 1;
  }
  /* V111-39 The pop-ups' slim bar: 26 px, a small title, compact tools, a round x. */
  header.slim {
    align-items: center;
    gap: 6px;
    min-height: 0;
    height: 26px;
    padding: 0 6px 0 10px;
    background: var(--page);
    border-bottom: 0;
    flex: none;
  }
  header.slim h3 {
    flex: 1 1 auto;
    min-width: 0;
    line-height: 26px;
    font-size: 0.75rem;
    font-weight: 600;
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
  }
  header.slim .tools {
    flex-wrap: nowrap;
    gap: 6px;
  }
  header.slim :global(.icon-btn) {
    width: 22px;
    height: 22px;
  }
  header.slim .tools :global(.check) {
    font-size: 0.72rem;
    color: var(--muted);
  }
  .round-x {
    position: relative;
    display: grid;
    place-items: center;
    flex: none;
    width: 18px;
    height: 18px;
    padding: 0;
    background: none;
    border: 0;
    border-radius: 50%;
    color: var(--dim);
    transition: background var(--fast) var(--ease), color var(--fast) var(--ease);
  }
  .round-x::before {
    content: '';
    position: absolute;
    inset: -3px;
  }
  .round-x:hover {
    background: var(--danger-solid);
    color: var(--on-solid);
  }
  .round-x:active {
    transform: scale(0.94);
  }
  /* The title keeps its words; tools wrap beside it. */
  h3 {
    flex: 1 0 auto;
    margin: 0;
    /* One chip row tall, so the title stays on the first row when the tools wrap. */
    line-height: 26px;
    font-size: 0.8rem;
    font-weight: 700;
    white-space: nowrap;
  }
  .room {
    flex: 1;
  }
  .tools {
    display: flex;
    flex: 0 1 auto;
    flex-wrap: wrap;
    justify-content: flex-end;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }
  /* A narrow card stacks: rows wrap, fields take the full width, so nothing clips.
     Secondary actions: put the inline button in `.wide-only` and a ⋯ button in
     `.narrow-only`; the card shows one of them. */
  .body :global(.wide-only),
  .body :global(.narrow-only) {
    display: contents;
  }
  .body :global(.narrow-only) {
    display: none;
  }
  @container (max-width: 320px) {
    .body :global(.line),
    .body :global(.row),
    .body :global(.top) {
      flex-wrap: wrap;
    }
    .body :global(input.field:not(.grow)),
    .body :global(.line > .select),
    .body :global(.row > .select) {
      flex: 1 1 100%;
      width: 100% !important;
    }
    /* A field beside a button keeps a usable width; the button drops below when it can't. */
    .body :global(input.field.grow) {
      flex: 1 1 140px;
    }
    .body :global(.btn) {
      max-width: 100%;
      height: auto;
      min-height: 27px;
      padding-block: 3px;
      white-space: normal;
      text-align: center;
    }
    .body :global(.wide-only) {
      display: none;
    }
    .body :global(.narrow-only) {
      display: contents;
    }
  }
  .scroller {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .pfoot {
    flex: none;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 10px;
    border-top: 1px solid var(--border);
    background: var(--surface);
  }
  .pfoot:empty {
    display: none;
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 10px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .fade {
    position: absolute;
    inset: auto 0 0;
    height: 22px;
    background: linear-gradient(to bottom, transparent, var(--surface));
    pointer-events: none;
    opacity: 0;
    transition: opacity var(--fast);
  }
  .fade.on {
    opacity: 1;
  }
  @media (forced-colors: active) {
    .fade {
      display: none;
    }
  }
  .body.flush {
    padding: 0;
    gap: 0;
  }
  .body :global(.field) {
    background: var(--bg);
    min-width: 0;
  }
  /* A short panel scrolls; its fields and rows keep their height (the poll's question
     field was squashed flat). */
  .body > :global(.field),
  .body > :global(input.field:not(.grow)),
  .body > :global(.line) {
    flex: none;
  }
  /* The start button stays in reach while the choices above scroll. V108-F58l Not in flush
     bodies: there a list keeps its own padded foot (it sat on the card edge). */
  .body:not(.flush) > :global(.foot) {
    position: sticky;
    bottom: -10px;
    margin-bottom: -10px;
    padding: 6px 0 10px;
    background: var(--surface);
    border-top: 1px solid var(--border);
  }
  /* V108-F58l `own`: a list that pads its own note (the viewer list). */
  .body :global(.note:not(.own)) {
    margin: 0;
    font-size: 0.78rem;
    color: var(--muted);
  }
  .body :global(.line) {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }
</style>
