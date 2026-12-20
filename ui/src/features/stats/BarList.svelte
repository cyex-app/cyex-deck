<!-- V115-ST6/ST8/ST9 Channels or categories with their time as a bar: picture, name, bar, time,
     share. A row opens its page when `onpick` is given. Fixed numeric columns: a long name cuts
     off sideways and never moves the bars or the numbers. V115-ST26 Sizes from layout.css: one
     picture slot (an avatar or box art in it), so names start at one x on every list. -->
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
          <ChannelName channel={r.channel} size={24} />
        {:else}
          <span class="cat">
            <span class="st-art"><CategoryTile name={r.category ?? null} size={18} /></span>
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
    grid-template-columns: minmax(0, 1fr) minmax(48px, 1.1fr) var(--st-num);
    align-items: center;
    gap: 12px;
    width: 100%;
    min-height: var(--st-row);
    padding: 4px var(--st-row-pad);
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
    grid-template-columns: minmax(0, 1fr) minmax(48px, 1.1fr) var(--st-num) var(--st-share);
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
    border-radius: var(--r-hair-3);
    overflow: hidden;
  }
  .fill {
    display: block;
    height: 100%;
    background: var(--accent-line);
    border-radius: var(--r-hair-3);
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
    align-items: center;
    gap: 8px;
  }
  .skel .pic {
    width: var(--st-pic);
    height: var(--st-pic);
    border-radius: var(--r-inner-3);
    background: var(--neutral-chip);
  }
  .skel .line {
    flex: 1;
    height: 8px;
    background: var(--neutral-chip);
    border-radius: var(--r-hair-3);
  }
  /* Keep the data columns aligned with the headings. */
  :global([data-corners='rounded']) .row {
    width: calc(100% - 8px);
    margin-inline: 4px;
    padding-inline: calc(var(--st-row-pad) - 4px);
    border-radius: var(--r-inner);
  }
</style>
