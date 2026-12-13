<!-- Live streams a page at a time (1.7). V115-08 Kept for the session by place and filter: another
     place (or this one again after leaving Discover) comes back as it was; a new filter loads
     from the top, as before. -->
<script lang="ts">
  import { untrack } from 'svelte';

  import WindowedGrid from '../../components/WindowedGrid.svelte';
  import type { ChannelCard } from '../../ipc/bindings/ChannelCard';
  import type { GameRef } from '../../ipc/bindings/GameRef';
  import type { Page } from '../../ipc/bindings/Page';
  import { settings } from '../../lib/settings.svelte';
  import { streamRank } from '../browse/cardRank';
  import type { Nav } from '../browse/open.svelte';
  import StreamCard from '../browse/StreamCard.svelte';
  import { visibleCards } from './hidden';
  import { keptList } from './cache.svelte';
  import type { Paged } from './paged.svelte';
  import PagedEnd from './PagedEnd.svelte';

  interface Props {
    load: (after: string | null) => Promise<Page<ChannelCard>>;
    /** Where the list shows (e.g. "streams", "category <slug>"); another one is kept apart. */
    place: string;
    /** Its sort, languages and tag; a new one loads the list again from the top. */
    filter: string;
    nav: Nav;
    oncategory?: (game: GameRef) => void;
    ontag?: (tag: string) => void;
    showGame?: boolean;
  }

  let { load, place, filter, nav, oncategory, ontag, showGame = true }: Props = $props();

  // V115-08 There before the first paint, so a kept list lays out whole and its spot is exact.
  // svelte-ignore state_referenced_locally
  let list = $state.raw<Paged<ChannelCard>>(keptList(`${place} ${filter}`, load));
  // svelte-ignore state_referenced_locally
  let was = { place, filter };

  // V108-N05 Inside a category its own name isn't a reason to hide (showGame is off there).
  const shown = $derived(
    visibleCards(
      { categories: settings.v.browse.hiddenCategories, tags: settings.v.browse.hiddenTags },
      list.items,
      { game: showGame },
    ),
  );

  const byId = (c: ChannelCard) => c.id;
  const rank = (c: ChannelCard) => streamRank(c, { game: showGame, tags: !!ontag });

  // Before the update draws, so the swap and its scroll spot land together.
  $effect.pre(() => {
    const now = { place, filter };
    if (now.place === was.place && now.filter === was.filter) return;
    const fresh = now.place === was.place;
    was = now;
    untrack(() => (list = keptList(`${now.place} ${now.filter}`, load, fresh)));
  });
</script>

<!-- V115-H1 Only the cards near the view are built. -->
<WindowedGrid items={shown} key={byId} min={250} rowGap={20} colGap={14} {rank} estimate={250} memo="cards">
  {#snippet item(c)}<StreamCard card={c} {nav} {oncategory} {ontag} {showGame} labels={list.labels[c.id]} />{/snippet}
</WindowedGrid>
<PagedEnd {list} shown={shown.length} empty="No one is live here right now." />
