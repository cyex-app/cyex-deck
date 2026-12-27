<!-- H3 The channels picked for multi-view (V118-100 Select, Ctrl+click or the card's menu), opened in one tab.
     V118-83 In a new tab or one that is open, V118-84 in the layout picked here. V118-100 It sits in
     the page's header, in the place of sorting, while there is something to open. -->
<script lang="ts">
  import Icon from '../../components/Icon.svelte';
  import LayoutArt from '../../components/LayoutArt.svelte';
  import { type MenuEntry, openMenu } from '../../components/menu.svelte';
  import { tooltip } from '../../components/tooltip.svelte';
  import { keyTaken } from '../../lib/escape';
  import { whoText } from '../../lib/who.svelte';
  import { drawing, layoutRows } from '../tabs/layoutMenu';
  import { MULTI_LABELS } from '../tabs/multiLayout';
  import { label } from '../tabs/tabs.svelte';
  import { LAYOUT_LABELS, type Layout, type Nav, picked } from './open.svelte';

  let { nav }: { nav: Nav } = $props();

  const BUTTONS: { layout: Layout; icon: 'tv' | 'panelRight' | 'chat' }[] = [
    { layout: 'stream', icon: 'tv' },
    { layout: 'both', icon: 'panelRight' },
    { layout: 'chat', icon: 'chat' },
  ];

  const where = $derived(picked.target ? label(picked.target) : 'New tab');
  const targets = $derived(picked.list.length ? picked.targets() : []);

  let bar = $state<HTMLElement>();
  /** Too narrow for the words: the tips say them. */
  const iconsOnly = () => !bar?.querySelector('.text')?.getClientRects().length;

  function whereMenu(): MenuEntry[] {
    const now = picked.target?.id ?? null;
    return [
      { label: 'New tab', icon: 'plus', checked: now === null, run: () => picked.setTarget(null) },
      'separator',
      ...targets.map(({ tab, fits, room }) => ({
        label: label(tab),
        icon: 'columns' as const,
        checked: now === tab.id,
        disabled: !fits,
        hint: fits ? undefined : 'No room',
        note: fits ? undefined : room,
        run: () => picked.setTarget(tab.id),
      })),
    ];
  }
</script>

<svelte:window
  onkeydown={(e) => {
    if (e.key === 'Escape' && picked.selecting && !keyTaken(e) && !e.isComposing) picked.setSelecting(false);
  }}
/>

{#if picked.active}
  <div class="bar" bind:this={bar} role="toolbar" aria-label="Multi-view">
    <span class="names" title={picked.list.map((c) => whoText(c.login, c.name)).join(', ')}>
      {#if picked.list.length}Open {picked.list.length === 1 ? whoText(picked.list[0].login, picked.list[0].name) : `${picked.list.length} channels`} as{:else}<span class="count">Click the channels you want</span>{/if}
    </span>
    {#if targets.length}
      <button class="pick" aria-haspopup="menu" aria-label="Where: {where}" use:tooltip={'Where they open'} onclick={(e) => openMenu(e.currentTarget, whereMenu(), 'start', true)}>
        <span class="where">{where}</span><Icon name="chevronDown" size={12} />
      </button>
    {/if}
    {#if picked.layout}
      {@const on = picked.layout}
      <button
        class="pick"
        aria-haspopup="menu"
        aria-label="Layout: {MULTI_LABELS[on]}"
        use:tooltip={`Layout: ${MULTI_LABELS[on]}`}
        onclick={(e) => openMenu(e.currentTarget, layoutRows(picked.count, on, (l) => picked.setLayout(l)))}
      >
        <LayoutArt columns={drawing(on, picked.count)} /><Icon name="chevronDown" size={12} />
      </button>
    {/if}
    {#each BUTTONS as b (b.layout)}
      <button class="open" disabled={!picked.list.length} aria-label={LAYOUT_LABELS[b.layout]} use:tooltip={{ label: LAYOUT_LABELS[b.layout], when: iconsOnly }} onclick={() => void picked.open(nav, b.layout)}>
        <Icon name={b.icon} size={14} /><span class="text">{LAYOUT_LABELS[b.layout]}</span>
      </button>
    {/each}
    <button class="clear" aria-label={picked.selecting ? 'Stop selecting' : 'Clear'} use:tooltip={picked.selecting ? 'Stop selecting' : 'Clear'} onclick={() => picked.setSelecting(false)}><Icon name="x" size={14} /></button>
  </div>
{/if}

<style>
  .bar {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .names {
    min-width: 0;
    margin-right: 4px;
    font-weight: 600;
    font-size: 0.85rem;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .count {
    color: var(--muted);
    font-weight: 400;
  }
  .open,
  .pick {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    padding: 0 10px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--r-control);
    color: var(--text);
    font-size: 0.8rem;
    white-space: nowrap;
  }
  .pick {
    padding: 0 8px;
  }
  .pick:hover {
    background: var(--surface-hover);
  }
  .where {
    max-width: 160px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .open:disabled {
    opacity: 0.4;
  }
  .open:not(:disabled):hover {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--accent-ink);
  }
  .clear {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    background: none;
    border: 0;
    border-radius: var(--r-control);
    color: var(--dim);
  }
  /* The header's own width (`container` there), as tabs can take a side of the window. */
  @container (max-width: 940px) {
    .text {
      display: none;
    }
  }
  @container (max-width: 640px) {
    .names {
      display: none;
    }
  }
  .clear:hover {
    background: var(--surface-hover);
    color: var(--text);
  }
</style>
