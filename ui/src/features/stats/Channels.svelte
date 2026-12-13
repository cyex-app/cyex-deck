<!-- V115-ST8 Every channel watched in the range: search, four sorts, a page per channel. -->
<script lang="ts">
  import Avatar from '../../components/Avatar.svelte';
  import EmptyState from '../../components/EmptyState.svelte';
  import Loading from '../../components/Loading.svelte';
  import SearchField from '../../components/SearchField.svelte';
  import Select from '../../components/Select.svelte';
  import WindowedGrid from '../../components/WindowedGrid.svelte';
  import { formatDate } from '../../lib/format';
  import { statsIpc, type WatchChannelRow } from '../../ipc/stats';
  import { formatWatch, plural, toRange } from './format';
  import { CHANNEL_SORTS, type ChannelSort, sortChannels } from './lists';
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

<div class="page">
  <div class="tools">
    <SearchField bind:value={search} placeholder={S.searchChannels} width="240px" small />
    <Select label="Sort" width="160px" value={sort} options={CHANNEL_SORTS} onchange={(v) => (sort = v as ChannelSort)} />
  </div>

  {#if !q.data}
    <Loading rows={8} />
  {:else if !rows.length}
    <div class="empty"><EmptyState icon="users" text={search.trim() ? S.noChannelMatch : S.noChannelsInRange} /></div>
  {:else}
    <div class="head" aria-hidden="true">
      <span></span><span>Channel</span><span class="r">Watched</span><span class="r">Days</span><span class="r">Last watched</span>
    </div>
    <WindowedGrid items={rows} key={byKey} estimate={37} memo="stats-channels">
      {#snippet item(r)}
        <button class="row" onclick={() => statsPlace.push({ kind: 'channel', key: r.key, name: r.name })}>
          <Avatar src={r.avatar} name={r.name} size={24} />
          <span class="name cap-text">{r.name}</span>
          <span class="r num">{formatWatch(r.secs)}</span>
          <span class="r num dim">{plural(r.days, 'day')}</span>
          <span class="r num dim">{r.lastMs ? formatDate(new Date(r.lastMs)) : ''}</span>
        </button>
      {/snippet}
    </WindowedGrid>
  {/if}
</div>

<style>
  .page {
    max-width: 960px;
  }
  .tools {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    margin-bottom: 12px;
  }
  .empty {
    display: flex;
    padding: 40px 0;
  }
  .head,
  .row {
    display: grid;
    grid-template-columns: 24px minmax(0, 1fr) 84px 76px 100px;
    align-items: center;
    gap: 12px;
    padding: 0 8px;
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
    min-height: 36px;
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
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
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
</style>
