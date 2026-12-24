<!-- H3 The channels picked for multi-view (Ctrl+click or the card's menu), opened in one tab.
     V118-83 In a new tab or one that is open, V118-84 in the layout picked here. -->
<script lang="ts">
  import Icon from '../../components/Icon.svelte';
  import LayoutArt from '../../components/LayoutArt.svelte';
  import { type MenuEntry, openMenu } from '../../components/menu.svelte';
  import { tooltip } from '../../components/tooltip.svelte';
  import { whoText } from '../../lib/who.svelte';
  import { drawing, layoutRows } from '../tabs/arrange';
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

{#if picked.list.length}
  <div class="bar" role="toolbar" aria-label="Multi-view">
    <span class="names" title={picked.list.map((c) => whoText(c.login, c.name)).join(', ')}>
      Multi-view <span class="count">{picked.list.length === 1 ? whoText(picked.list[0].login, picked.list[0].name) : `${picked.list.length} channels`}</span>
    </span>
    {#if targets.length}
      <button class="pick" aria-haspopup="menu" aria-label="Where: {where}" use:tooltip={'Where they open'} onclick={(e) => openMenu(e.currentTarget, whereMenu())}>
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
      <button class="open" onclick={() => void picked.open(nav, b.layout)}>
        <Icon name={b.icon} size={14} />{LAYOUT_LABELS[b.layout]}
      </button>
    {/each}
    <button class="clear" aria-label="Clear" use:tooltip={'Clear'} onclick={() => picked.clear()}><Icon name="x" size={14} /></button>
  </div>
{/if}

<style>
  .bar {
    position: absolute;
    left: 50%;
    bottom: 16px;
    z-index: var(--z-panel);
    transform: translateX(-50%);
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: center;
    gap: 6px;
    width: max-content;
    max-width: calc(100% - 32px);
    padding: 6px 6px 6px 12px;
    background: var(--elevated);
    border: 1px solid var(--border-strong);
    border-radius: var(--r-control);
    box-shadow: var(--shadow-pop);
  }
  .names {
    max-width: 260px;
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
  .open:hover {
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
  .clear:hover {
    background: var(--surface-hover);
    color: var(--text);
  }
</style>
