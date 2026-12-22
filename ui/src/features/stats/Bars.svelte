<!-- V115-ST8/ST9/ST11 Column bars: watch time per month, messages per day. Each bar has its tooltip;
     labels under the first, the middle and the last bar keep it readable at any width. -->
<script lang="ts">
  import { tooltip } from '../../components/tooltip.svelte';
  import type { Column } from './types';

  interface Props {
    columns: readonly Column[];
    /** What the chart shows, for screen readers. */
    label: string;
    height?: number;
    /** Label every bar (12 months), else only the ends and the middle (30 days). */
    allLabels?: boolean;
  }

  let { columns, label, height = 96, allLabels = false }: Props = $props();

  const max = $derived(columns.reduce((m, c) => Math.max(m, c.value), 0));
  const mid = $derived(Math.floor((columns.length - 1) / 2));
  const shows = (i: number) => allLabels || i === 0 || i === mid || i === columns.length - 1;
</script>

<figure class="bars" aria-label={label}>
  <div class="plot" style:height="{height}px">
    {#each columns as c (c.key)}
      <span class="col" use:tooltip={{ label: c.tip }} role="img" aria-label={c.tip}>
        <span class="bar" class:zero={!c.value} style:height="{max > 0 && c.value > 0 ? Math.max(3, (c.value / max) * 100) : 0}%"></span>
      </span>
    {/each}
  </div>
  <div class="axis" aria-hidden="true">
    {#each columns as c, i (c.key)}
      <span>{shows(i) ? c.label : ''}</span>
    {/each}
  </div>
</figure>

<style>
  .bars {
    margin: 0;
  }
  .plot {
    display: flex;
    align-items: flex-end;
    gap: 3px;
    padding: 6px 6px 0;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--r-surface);
  }
  .col {
    flex: 1;
    display: flex;
    align-items: flex-end;
    height: 100%;
    min-width: 0;
  }
  .col:hover .bar {
    opacity: 0.75;
  }
  .bar {
    width: 100%;
    background: var(--accent-line);
    border-radius: var(--r-hair-3) var(--r-hair-3) 0 0;
  }
  .bar.zero {
    height: 1px !important;
    background: var(--border);
  }
  .axis {
    display: flex;
    gap: 3px;
    padding: 3px 7px 0;
    color: var(--dim);
    font-size: 0.7rem;
    font-variant-numeric: tabular-nums;
  }
  .axis span {
    flex: 1;
    min-width: 0;
    overflow: visible;
    text-align: center;
    white-space: nowrap;
  }
</style>
