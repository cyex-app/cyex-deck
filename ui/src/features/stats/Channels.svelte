<!-- V115-ST8 Every channel watched in the range: search, four sorts, a page per channel. -->
<script lang="ts">
  import EmptyState from '../../components/EmptyState.svelte';
  import Loading from '../../components/Loading.svelte';
  import SearchField from '../../components/SearchField.svelte';
  import Select from '../../components/Select.svelte';
  import WindowedGrid from '../../components/WindowedGrid.svelte';
  import { formatDate } from '../../lib/format';
  import { statsIpc, type WatchChannelRow } from '../../ipc/stats';
  import ChannelName from './ChannelName.svelte';
  import { formatWatch, plural, toRange } from './format';
  import { CHANNEL_SORTS, type ChannelSort, sortChannels } from './lists';
  import { lookups } from './lookup.svelte';
  import { query } from './query.svelte';
  import { S } from './strings';
  import { statsPlace } from './view.svelte';

  let search = $state('');
  let sort = $state<ChannelSort>('most');

  const q = query(() => {
    void statsPlace.rev;
    return statsIpc.channels(toRange(statsPlace.range));
  });
  const rows = $derived(sortChannels(q.data ?? [], sort, search));
  const byKey = (r: WatchChannelRow) => r.key;
</script>

<div class="st-page st-col">
  <section>
    <div class="st-tools">
      <SearchField bind:value={search} placeholder={S.searchChannels} width="240px" small />
      <Select label="Sort" width="160px" value={sort} options={CHANNEL_SORTS} onchange={(v) => (sort = v as ChannelSort)} />
    </div>

    {#if !q.data}
      <Loading rows={8} />
    {:else if !rows.length}
      <div class="st-empty"><EmptyState icon="users" text={search.trim() ? S.noChannelMatch : S.noChannelsInRange} /></div>
    {:else}
      <div class="head" aria-hidden="true">
        <span>Channel</span><span class="r">Watched</span><span class="r">Days</span><span class="r">Last watched</span>
      </div>
      <WindowedGrid items={rows} key={byKey} estimate={37} memo="stats-channels">
        {#snippet item(r)}
          <button class="row" onclick={() => statsPlace.push({ kind: 'channel', key: r.key, name: lookups.label(r) })}>
            <ChannelName channel={r} size={24} />
            <span class="r num">{formatWatch(r.secs)}</span>
            <span class="r num dim">{plural(r.days, 'day')}</span>
            <span class="r num dim">{r.lastMs ? formatDate(new Date(r.lastMs)) : ''}</span>
          </button>
        {/snippet}
      </WindowedGrid>
    {/if}
  </section>
</div>

<style>
  /* V115-ST26 Layout from layout.css: name takes the slack, numbers end on the column's edge. */
  .head,
  .row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) var(--st-num) var(--st-num) var(--st-date);
    align-items: center;
    gap: 12px;
    padding: 0 var(--st-row-pad);
  }
  .head {
    padding-bottom: 6px;
    border-bottom: 1px solid var(--border);
    color: var(--dim);
    font-size: var(--text-label, 0.68rem);
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }
  .row {
    width: 100%;
    min-height: var(--st-row);
    background: none;
    border: none;
    border-bottom: 1px solid var(--border);
    border-radius: 0;
    color: var(--text);
    font: inherit;
    font-size: 0.85rem;
    text-align: left;
  }
  .row:hover {
    background: var(--row-hover);
  }
  .row:focus-visible {
    outline-offset: -2px;
  }
  .r {
    text-align: right;
  }
  .num {
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .dim {
    color: var(--muted);
  }
  /* Keep the data columns aligned with the headings. */
  :global([data-corners='rounded']) .row {
    width: calc(100% - 8px);
    margin-inline: 4px;
    padding-inline: calc(var(--st-row-pad) - 4px);
    border-radius: var(--r-inner);
  }
</style>
