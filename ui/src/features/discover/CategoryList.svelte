<!-- Categories by viewers (1.7), with the ones you follow first (H4). -->
<script lang="ts">
  import { onMount } from 'svelte';

  import WindowedGrid from '../../components/WindowedGrid.svelte';
  import type { Category } from '../../ipc/bindings/Category';
  import { discoverIpc } from '../../ipc/browse';
  import { accounts } from '../../lib/accounts.svelte';
  import CategoryCard from './CategoryCard.svelte';
  import { settings } from '../../lib/settings.svelte';
  import { discover } from './discover.svelte';
  import { visibleCategories } from './hidden';
  import { Paged } from './paged.svelte';
  import PagedEnd from './PagedEnd.svelte';

  const list = new Paged<Category>((after) => discoverIpc.categories(after));
  let followed = $state.raw<Category[]>([]);
  let settled = $state(false);

  // V108-N05
  const hidden = $derived({ categories: settings.v.browse.hiddenCategories, tags: [] });
  const shownFollowed = $derived(visibleCategories(hidden, followed));
  const shownAll = $derived(visibleCategories(hidden, list.items));

  const account = $derived(accounts.list.find((a) => a.isDefault && a.features.includes('follow'))?.userId);

  onMount(() => void list.reset());

  $effect(() => {
    const id = account;
    let alive = true;
    followed = [];
    // The grid waits for this, so "Yours" doesn't push it down after it shows.
    settled = !id;
    if (id) {
      discoverIpc
        .followedCategories(id)
        .then((c) => alive && (followed = c.sort((a, b) => b.viewers - a.viewers)))
        .catch(() => {})
        .finally(() => alive && (settled = true));
    }
    return () => (alive = false);
  });

  const open = (c: Category) => discover.go({ kind: 'category', slug: c.slug, name: c.name });
  const byId = (c: Category) => c.id;
</script>

{#if shownFollowed.length}
  <h2>Yours</h2>
  <div class="grid">
    {#each shownFollowed as c (c.id)}<CategoryCard category={c} onopen={open} />{/each}
  </div>
  <h2>All</h2>
{/if}
{#if settled}
  <!-- V115-H1 Only the categories near the view are built. -->
  <div class="all">
    <WindowedGrid items={shownAll} key={byId} min={118} rowGap={16} colGap={12} estimate={200} memo="categories">
      {#snippet item(c)}<CategoryCard category={c} onopen={open} />{/snippet}
    </WindowedGrid>
  </div>
{/if}
<PagedEnd {list} shown={shownAll.length} empty="No categories right now." />

<style>
  h2 {
    margin: 4px 0 10px;
    font-size: 0.85rem;
    font-weight: 700;
    color: var(--muted);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(118px, 1fr));
    gap: 16px 12px;
    margin-bottom: 18px;
  }
  .all {
    margin-bottom: 18px;
  }
</style>
