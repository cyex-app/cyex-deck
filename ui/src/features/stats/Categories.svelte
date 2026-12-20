<!-- V115-ST9 Every category watched in the range: search, three sorts, a page per category. -->
<script lang="ts">
  import EmptyState from '../../components/EmptyState.svelte';
  import Loading from '../../components/Loading.svelte';
  import SearchField from '../../components/SearchField.svelte';
  import Select from '../../components/Select.svelte';
  import WindowedGrid from '../../components/WindowedGrid.svelte';
  import { statsIpc, type WatchCategoryRow } from '../../ipc/stats';
  import CategoryTile from './CategoryTile.svelte';
  import { formatWatch, plural, toRange } from './format';
  import { CATEGORY_SORTS, type CategorySort, categoryName, sortCategories } from './lists';
  import { query } from './query.svelte';
  import { S } from './strings';
  import { statsPlace } from './view.svelte';

  let search = $state('');
  let sort = $state<CategorySort>('most');

  const q = query(() => {
    void statsPlace.rev;
    return statsIpc.categories(toRange(statsPlace.range));
  });
  const rows = $derived(sortCategories(q.data ?? [], sort, search));
  const byName = (r: WatchCategoryRow) => r.name ?? '';
</script>

<div class="st-page st-col">
  <section>
    <div class="st-tools">
      <SearchField bind:value={search} placeholder={S.searchCategories} width="240px" small />
      <Select label="Sort" width="160px" value={sort} options={CATEGORY_SORTS} onchange={(v) => (sort = v as CategorySort)} />
    </div>

    {#if !q.data}
      <Loading rows={8} />
    {:else if !rows.length}
      <div class="st-empty"><EmptyState icon="grid" text={search.trim() ? S.noCategoryMatch : S.noCategoriesInRange} /></div>
    {:else}
      <WindowedGrid items={rows} key={byName} estimate={37} memo="stats-categories">
        {#snippet item(r)}
          <button class="row" onclick={() => statsPlace.push({ kind: 'category', name: r.name })}>
            <span class="cat"><span class="st-art"><CategoryTile name={r.name} size={18} /></span><span class="name cap-text clip">{categoryName(r.name)}</span></span>
            <span class="num">{formatWatch(r.secs)}</span>
            <span class="num dim">{plural(r.channels, 'channel')}</span>
          </button>
        {/snippet}
      </WindowedGrid>
    {/if}
  </section>
</div>

<style>
  /* V115-ST26 Layout from layout.css: picture slot, name (the slack), numbers on the column's edge. */
  .row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) var(--st-num) var(--st-date);
    align-items: center;
    gap: 12px;
    width: 100%;
    min-height: var(--st-row);
    padding: 0 var(--st-row-pad);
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
  .num {
    font-variant-numeric: tabular-nums;
    text-align: right;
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
