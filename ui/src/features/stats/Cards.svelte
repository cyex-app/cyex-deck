<!-- V115-ST6/ST8 A row of number cards: label, value, an optional tooltip and dim line. Equal
     widths; labels are short and sentence case (the global `.label` caps and tracking made
     them too wide), cut off sideways only. V115-ST26 They fill the column in equal parts: all in
     one row up to six, else two rows; a narrow column wraps them at 136 px. -->
<script lang="ts">
  import { tooltip } from '../../components/tooltip.svelte';
  import type { StatCard } from './types';

  interface Props {
    cards: readonly StatCard[];
    /** Skeleton: the same boxes with no numbers yet. */
    loading?: boolean;
  }

  let { cards, loading = false }: Props = $props();

  const cols = $derived(cards.length <= 6 ? Math.max(1, cards.length) : Math.ceil(cards.length / 2));
</script>

<div class="wrap">
  <div class="cards" style:--cols={cols}>
    {#each cards as c (c.label)}
      <div class="card" use:tooltip={{ label: c.tip ?? '', when: () => !!c.tip }}>
        <span class="what">{c.label}</span>
        <b class:wait={loading}>{loading ? '' : c.value}</b>
        {#if c.sub}<span class="sub">{c.sub}</span>{/if}
      </div>
    {/each}
  </div>
</div>

<style>
  .wrap {
    container-type: inline-size;
  }
  .cards {
    display: grid;
    grid-template-columns: repeat(var(--cols), minmax(0, 1fr));
    gap: 10px;
  }
  @container (max-width: 640px) {
    .cards {
      grid-template-columns: repeat(auto-fit, minmax(136px, 1fr));
    }
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    padding: 10px 12px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--r-surface);
  }
  .what,
  .sub {
    overflow: hidden;
    color: var(--dim);
    font-size: 0.78rem;
    line-height: 1.4;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  b {
    min-height: 1.45em;
    overflow: hidden;
    font-size: 1.05rem;
    line-height: 1.45;
    font-variant-numeric: tabular-nums;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  b.wait {
    width: 60%;
    background: var(--neutral-chip);
    border-radius: var(--r-inner-3);
  }
  .sub {
    font-variant-numeric: tabular-nums;
  }
</style>
