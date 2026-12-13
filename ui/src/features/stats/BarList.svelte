<!-- V115-ST6/ST8/ST9 Channels or categories with their time as a bar: picture, name, bar, time,
     share. A row opens its page when `onpick` is given. -->
<script lang="ts">
  import Avatar from '../../components/Avatar.svelte';
  import CategoryTile from './CategoryTile.svelte';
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
</script>

<ol class="bars">
  {#if loading && !rows.length}
    {#each { length: loading } as _, i (i)}
      <li class="row skel" aria-hidden="true"><span class="pic"></span><span class="line"></span></li>
    {/each}
  {/if}
  {#each rows as r (r.key)}
    <li>
      <button class="row" disabled={!onpick} onclick={() => onpick?.(r)}>
        {#if r.tile}<CategoryTile name={r.name} size={18} />{:else}<Avatar src={r.avatar} name={r.name} size={22} />{/if}
        <span class="name cap-text">{r.name}</span>
        <span class="track" aria-hidden="true"><span class="fill" style:width="{barWidth(r.secs, max)}%"></span></span>
        <span class="time">{formatWatch(r.secs)}</span>
        {#if r.share !== undefined}<span class="share">{r.share}</span>{/if}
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
    grid-template-columns: auto minmax(80px, 1fr) minmax(60px, 1.4fr) 64px auto;
    align-items: center;
    gap: 10px;
    width: 100%;
    min-height: 32px;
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
    min-width: 3.4em;
    color: var(--dim);
  }
  .skel {
    display: flex;
    gap: 10px;
  }
  .skel .pic {
    width: 22px;
    height: 22px;
    border-radius: 50%;
    background: var(--neutral-chip);
  }
  .skel .line {
    flex: 1;
    height: 8px;
    background: var(--neutral-chip);
    border-radius: var(--radius);
  }
</style>
