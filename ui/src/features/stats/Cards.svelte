<!-- V115-ST6/ST8 A row of number cards: label, value, an optional tooltip and dim line. Equal
     widths; labels are short and sentence case (the global `.label` caps and tracking made
     them too wide), cut off sideways only. -->
<script lang="ts">
  import { tooltip } from '../../components/tooltip.svelte';
  import type { StatCard } from './types';

  interface Props {
    cards: readonly StatCard[];
    /** Skeleton: the same boxes with no numbers yet. */
    loading?: boolean;
  }

  let { cards, loading = false }: Props = $props();
</script>

<div class="cards">
  {#each cards as c (c.label)}
    <div class="card" use:tooltip={{ label: c.tip ?? '', when: () => !!c.tip }}>
      <span class="what">{c.label}</span>
      <b class:wait={loading}>{loading ? '' : c.value}</b>
      {#if c.sub}<span class="sub">{c.sub}</span>{/if}
    </div>
  {/each}
</div>

<style>
  .cards {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(136px, 1fr));
    gap: 10px;
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    padding: 10px 12px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius);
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
    border-radius: var(--radius);
  }
  .sub {
    font-variant-numeric: tabular-nums;
  }
</style>
