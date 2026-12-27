<!-- V106-03 The custom themes: one trigger, a menu under it. Picking keeps the menu open; New closes it. -->
<script lang="ts">
  import { tick } from 'svelte';

  import Icon from '../../components/Icon.svelte';
  import Popover from '../../components/Popover.svelte';
  import type { CustomTheme } from '../../ipc/bindings/CustomTheme';
  import { scrollBehavior } from '../../lib/motion';
  import { scrollWithin } from '../../lib/scrollWithin';
  import { PLAIN_PREVIEW } from './themes';
  import { updateAvailable, updateLabel } from './themeLink';

  interface Props {
    themes: CustomTheme[];
    /** The theme in use (`appearance.themeId`); may be a built-in or empty. */
    activeId: string;
    onpick: (id: string) => void;
    onnew: () => Promise<void>;
    /** V106 ra-3 The accent as the UI paints it for that theme. */
    fill: (t: CustomTheme) => string;
  }

  let { themes, activeId, onpick, onnew, fill }: Props = $props();

  let open = $state(false);

  const active = $derived(themes.find((t) => t.id === activeId) ?? null);
  const bg = (t: CustomTheme) => t.colors.bg ?? PLAIN_PREVIEW[t.base].bg;

  /** Set after New; the editor appears once the new theme is the active one. */
  let pendingFrom: string | null = null;
  async function create() {
    open = false;
    pendingFrom = activeId;
    await onnew();
  }
  $effect(() => {
    if (pendingFrom === null || !active || active.id === pendingFrom) return;
    pendingFrom = null;
    void tick().then(() => {
      const editor = document.querySelector<HTMLElement>('[data-theme-editor]');
      if (editor) scrollWithin(editor, 'nearest', scrollBehavior());
    });
  });
</script>

<div class="wrap">
  <button class="field pick" class:on={!!active} aria-label={active ? `Custom themes: ${active.name}` : undefined}
    aria-haspopup="menu" aria-expanded={open} onclick={() => (open = !open)}>
    {#if active}
      <span class="sw small" style:background={bg(active)}><u style:background={fill(active)}></u></span>
    {/if}
    <span class="name">{active ? active.name : 'Custom themes'}</span>
    <Icon name={open ? 'chevronUp' : 'chevronDown'} size={14} />
  </button>
  <Popover bind:open align="start" role="menu" label="Custom themes">
    <div class="panel">
      {#if themes.length}
        <div class="list">
          {#each themes as t (t.id)}
            {@const on = t.id === activeId}
            {@const next = updateAvailable(t.link)}
            <button class="row" role="menuitemradio" aria-checked={on} onclick={() => onpick(t.id)}>
              <span class="sw" style:background={bg(t)}><u style:background={fill(t)}></u></span>
              <span class="name">{t.name}</span>
              {#if next !== null}<span class="upd" title={updateLabel(next)}>v{next}</span>{/if}
              <span class="tick">{#if on}<Icon name="check" size={14} />{/if}</span>
            </button>
          {/each}
        </div>
        <div class="sep" role="separator"></div>
      {/if}
      <button class="row" role="menuitem" onclick={() => void create()}>
        <Icon name="plus" size={14} />
        <span class="name">New</span>
      </button>
    </div>
  </Popover>
</div>

<style>
  .wrap {
    position: relative;
    flex: none;
  }
  .pick {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    height: 30px;
    /* V106 a-3 A fixed width: picking a theme with a longer name doesn't move the row. */
    width: 180px;
    color: var(--text);
    cursor: pointer;
  }
  .pick:hover:not(.on) {
    border-color: var(--dim);
  }
  /* V106 s2-1 A neutral fill, so it shows with any accent. */
  .pick.on {
    background: var(--neutral-chip);
    border-color: var(--pick-edge);
  }
  .pick :global(svg) {
    flex: none;
    color: var(--dim);
  }
  .panel {
    display: flex;
    flex-direction: column;
    min-width: 220px;
    max-width: 320px;
  }
  .list {
    max-height: 300px;
    overflow-y: auto;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    height: 30px;
    padding: 0 8px;
    background: none;
    border: 0;
    border-radius: var(--r-inner-3);
    color: var(--text);
    text-align: left;
  }
  .row:hover {
    background: var(--surface-hover);
  }
  /* V106 ra-2 The ring sits inside the row: the scroller is as wide as the rows and clips it.
     V108-F55 Only the ring: the keyboard's row never looks like the pointer's. */
  .row:focus-visible {
    outline-offset: -2px;
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  /* V109-T01 A newer version of a theme from a link. */
  .upd {
    flex: none;
    padding: 0 5px;
    border: 1px solid var(--accent-border);
    border-radius: var(--r-surface-2);
    color: var(--text);
    font-size: var(--text-hint);
    line-height: 16px;
  }
  .tick {
    flex: none;
    width: 14px;
    height: 14px;
  }
  .tick :global(svg) {
    color: var(--accent-text);
  }
  .sw {
    position: relative;
    flex: none;
    width: 22px;
    height: 14px;
    border: 1px solid var(--border-strong);
    border-radius: var(--r-inner);
    overflow: hidden;
  }
  .sw.small {
    width: 16px;
    height: 12px;
  }
  .sw u {
    position: absolute;
    inset: 0 0 0 auto;
    width: 5px;
  }
  .sw.small u {
    width: 4px;
  }
  .sep {
    height: 1px;
    margin: 4px 0;
    background: var(--border);
  }
</style>
