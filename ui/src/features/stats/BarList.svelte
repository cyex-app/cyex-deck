<!-- V115-ST6/ST8/ST9 Channels or categories with their time as a bar: picture, name, bar, time,
     share. A row opens its page when `onpick` is given. Fixed numeric columns: a long name cuts
     off sideways and never moves the bars or the numbers. -->
<script lang="ts">
  import { cutTip } from '../../lib/cutTip';
  import CategoryTile from './CategoryTile.svelte';
  import ChannelName from './ChannelName.svelte';
  import { formatWatch } from './format';
  import { barWidth } from './lists';
  import type { BarRow } from './types';

  interface Props {
    rows: readonly BarRow[];
    onpick?: (row: BarRow) => void;
    /** Skeleton rows while loading. */
    loading?: number;
  }

  let { rows, onpick, loading = 0 }: Props = $props();

  const max = $derived(rows.reduce((m, r) => Math.max(m, r.secs), 0));
  const shares = $derived(rows.some((r) => r.share !== undefined));
</script>

<ol class="bars" class:shares>
  {#if loading && !rows.length}
    {#each { length: loading } as _, i (i)}
      <li class="row skel" aria-hidden="true"><span class="pic"></span><span class="line"></span></li>
    {/each}
  {/if}
  {#each rows as r (r.key)}
    <li>
      <button class="row" disabled={!onpick} onclick={() => onpick?.(r)}>
        {#if r.channel}
          <ChannelName channel={r.channel} size={22} />
        {:else}
          <span class="cat">
            <CategoryTile name={r.category ?? null} size={18} />
            <span class="name cap-text clip" use:cutTip={r.name}>{r.name}</span>
          </span>
        {/if}
        <span class="track" aria-hidden="true"><span class="fill" style:width="{barWidth(r.secs, max)}%"></span></span>
        <span class="time">{formatWatch(r.secs)}</span>
        {#if shares}<span class="share">{r.share ?? ''}</span>{/if}
      </button>
    </li>
  {/each}
</ol>

<style>
  .bars {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(48px, 1.1fr) 64px;
    align-items: center;
    gap: 12px;
    width: 100%;
    min-height: 34px;
    padding: 4px 8px;
    background: none;
    border: none;
    border-bottom: 1px solid var(--border);
    border-radius: 0;
    color: var(--text);
    font: inherit;
    font-size: 0.85rem;
    text-align: left;
  }
  .shares .row {
    grid-template-columns: minmax(0, 1fr) minmax(48px, 1.1fr) 64px 44px;
  }
  .row:not(:disabled):hover {
    background: var(--row-hover);
  }
  .row:disabled {
    opacity: 1;
    cursor: default;
  }
  .row:focus-visible {
    outline-offset: -2px;
  }
  .cat {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .track {
    height: 6px;
    background: var(--neutral-chip);
    border-radius: var(--radius);
    overflow: hidden;
  }
  .fill {
    display: block;
    height: 100%;
    background: var(--accent-line);
    border-radius: var(--radius);
  }
  .time,
  .share {
    color: var(--muted);
    font-variant-numeric: tabular-nums;
    text-align: right;
    white-space: nowrap;
  }
  .share {
    color: var(--dim);
  }
  .skel {
    display: flex;
    gap: 10px;
  }
  .skel .pic {
    width: 22px;
    height: 22px;
    border-radius: var(--radius);
    background: var(--neutral-chip);
  }
  .skel .line {
    flex: 1;
    height: 8px;
    background: var(--neutral-chip);
    border-radius: var(--radius);
  }
</style>
