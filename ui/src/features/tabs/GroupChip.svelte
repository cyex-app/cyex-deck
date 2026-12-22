<!-- U5 A tab group's label. Click folds its tabs away; dropping a tab on it adds the tab.
     A folded group lights up like its brightest tab (U9). -->
<script lang="ts">
  import { tooltip } from '../../components/tooltip.svelte';
  import type { TabGroup } from '../../ipc/bindings/TabGroup';
  import { drag } from './drag.svelte';
  import { GROUP_COLORS } from './groupColors';
  import MentionCount from './MentionCount.svelte';
  import { tabs } from './tabs.svelte';

  interface Props {
    group: TabGroup;
    count: number;
    vertical: boolean;
    onmenu: (e: MouseEvent) => void;
  }

  let { group, count, vertical, onmenu }: Props = $props();

  const unread = $derived.by(() => {
    if (!group.collapsed) return null;
    let state: 'message' | 'mention' | null = null;
    for (const t of tabs.list) {
      if (t.group !== group.id) continue;
      const u = tabs.unreadState(t);
      if (u === 'mention') return u;
      state ??= u;
    }
    return state;
  });

  /** V107-Mr Its folded tabs' unseen mentions. */
  const mentions = $derived(
    unread === 'mention' ? tabs.list.reduce((n, t) => n + (t.group === group.id ? tabs.mentionCount(t) : 0), 0) : 0,
  );

  const over = $derived(drag.item?.kind === 'tab' && drag.target?.kind === 'group' && drag.target.id === group.id);

  function toggle() {
    void tabs.apply({ op: 'editGroup', group: group.id, name: null, color: null, collapsed: !group.collapsed });
  }
</script>

<button
  class="chip"
  class:vertical
  class:collapsed={group.collapsed}
  class:over
  class:message={unread === 'message'}
  class:mention={unread === 'mention'}
  data-group-id={group.id}
  style:--group={GROUP_COLORS[group.color].css}
  onclick={toggle}
  oncontextmenu={(e) => {
    e.preventDefault();
    onmenu(e);
  }}
  use:tooltip={{
    label: group.collapsed ? `Show ${count} tabs` : 'Fold this group',
    hint: 'Right-click to rename, recolor or ungroup.',
  }}
>
  <span class="dot"></span>
  {#if group.name}<span class="name">{group.name}</span>{/if}
  {#if group.collapsed}<span class="count">{count}</span>{/if}
  <!-- V116-03 Over the corner in a row of tabs: the chip keeps its width. -->
  {#if unread === 'mention'}<MentionCount count={mentions} corner={!vertical} />{/if}
</button>

<style>
  .chip {
    display: flex;
    align-items: center;
    gap: var(--pill-gap, 6px);
    flex: none;
    max-width: 160px;
    height: calc(var(--tab-h) - 6px);
    padding: 0 var(--chip-pad, 8px);
    background: none;
    border: 1px solid var(--group);
    border-radius: var(--r-control);
    font-size: var(--tab-font);
    font-weight: 700;
    color: var(--text);
  }
  .chip:not(.vertical) {
    position: relative;
    align-self: center;
    /* V116-03 The mention badge over the top right corner, in the gap above the chip. */
    --corner-top: -6px;
    --corner-right: -5px;
  }
  .chip.vertical {
    min-width: 0;
    max-width: none;
    margin-top: 4px;
  }
  .chip:hover,
  .over {
    background: var(--surface-hover);
  }
  .over {
    box-shadow: 0 0 0 2px var(--accent-border);
  }
  .dot {
    width: 8px;
    height: 8px;
    flex: none;
    border-radius: 50%;
    background: var(--group);
  }
  .name {
    flex: 0 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .count {
    flex: none;
    color: var(--muted);
    font-weight: 600;
  }
  .message .count,
  .mention .count {
    color: var(--text);
  }
  /* V107-Mr Like a tab: the label underlined in accent text, the count after it. */
  .mention .name {
    text-decoration: underline 2px var(--accent-text);
    text-decoration-skip-ink: none;
    text-underline-offset: 4px;
    /* The box clips at the padding edge: room for the underline, layout unchanged. */
    padding-bottom: 3px;
    margin-bottom: -3px;
  }
</style>
