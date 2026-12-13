<!-- V115-ST6/ST8 A row of number cards: label, value, an optional tooltip and dim line. -->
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
      <span class="label">{c.label}</span>
      <b class:wait={loading}>{loading ? '' : c.value}</b>
      {#if c.sub}<span class="sub">{c.sub}</span>{/if}
    </div>
  {/each}
</div>

<style>
  .cards {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(132px, 1fr));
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
  .label {
    color: var(--dim);
    font-size: 0.75rem;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  b {
    min-height: 1.45em;
    font-size: 1.05rem;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  b.wait {
    width: 60%;
    background: var(--neutral-chip);
    border-radius: var(--radius);
  }
  .sub {
    color: var(--dim);
    font-size: 0.75rem;
    font-variant-numeric: tabular-nums;
  }
</style>
