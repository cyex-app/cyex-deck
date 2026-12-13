<!-- Live streams a page at a time (1.7). Starts over when `key` changes. -->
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
  import { Paged } from './paged.svelte';
  import PagedEnd from './PagedEnd.svelte';

  interface Props {
    load: (after: string | null) => Promise<Page<ChannelCard>>;
    /** What the list shows; a new one loads it again. */
    key: string;
    nav: Nav;
    oncategory?: (game: GameRef) => void;
    ontag?: (tag: string) => void;
    showGame?: boolean;
  }

  let { load, key, nav, oncategory, ontag, showGame = true }: Props = $props();

  // svelte-ignore state_referenced_locally
  const list = new Paged<ChannelCard>(load);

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

  $effect(() => {
    void key;
    untrack(() => void list.reset(load));
  });
</script>

<!-- V115-H1 Only the cards near the view are built. -->
<WindowedGrid items={shown} key={byId} min={250} rowGap={20} colGap={14} {rank} estimate={250} memo="cards">
  {#snippet item(c)}<StreamCard card={c} {nav} {oncategory} {ontag} {showGame} labels={list.labels[c.id]} />{/snippet}
</WindowedGrid>
<PagedEnd {list} shown={shown.length} empty="No one is live here right now." />
