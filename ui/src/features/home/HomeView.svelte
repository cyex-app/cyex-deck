<!-- Home (1.6): channels you follow, live ones first, as a grid or a list. Starred channels
     (H2) sit on top; the filter box and sorting are H1. -->
<script lang="ts">
  import { untrack } from 'svelte';

  import Avatar from '../../components/Avatar.svelte';
  import Button from '../../components/Button.svelte';
  import Icon from '../../components/Icon.svelte';
  import IconButton from '../../components/IconButton.svelte';
  import { type MenuEntry, openMenuAt } from '../../components/menu.svelte';
  import type { ChannelCard } from '../../ipc/bindings/ChannelCard';
  import type { GameRef } from '../../ipc/bindings/GameRef';
  import { accounts } from '../../lib/accounts.svelte';
  import { settings } from '../../lib/settings.svelte';
  import ChannelRow from '../browse/ChannelRow.svelte';
  import ChannelTile from '../browse/ChannelTile.svelte';
  import { type Sections, filterSections, sortedSections } from '../browse/lists';
  import { streamRank, tileRank } from '../browse/cardRank';
  import WindowedGrid from '../../components/WindowedGrid.svelte';
  import { nowMinute } from '../../lib/clock.svelte';
  import { nextText } from '../browse/schedule';
  import { type Nav, picked } from '../browse/open.svelte';
  import Peek from '../browse/Peek.svelte';
  import PickedBar from '../browse/PickedBar.svelte';
  import StreamCard from '../browse/StreamCard.svelte';
  import { discover } from '../discover/discover.svelte';
  import { visibleCards } from '../discover/hidden';
  import { home } from './home.svelte';
  import RecapsRow from './RecapsRow.svelte';
  import { sortEntries } from './sortMenu';
  import Loading from '../../components/Loading.svelte';
  import SearchField from '../../components/SearchField.svelte';
  import { keepScroll } from '../../lib/keepScroll';

  interface Props {
    /** Opens a tab. */
    onopen: (tabId: string) => void;
    ondiscover: () => void;
    onsignin: () => void;
  }

  let { onopen, ondiscover, onsignin }: Props = $props();

  const nav: Nav = { show: (id) => onopen(id), account: () => home.account };

  let query = $state('');
  let offlineOpen = $state(true);

  const prefs = $derived(settings.v.browse);
  const grid = $derived(prefs.layout === 'grid');
  // V108-N05 Live channels with a hidden tag are left out. A hidden category is not: you follow them (user, 2026/11/01).
  const hiddenIn = $derived({ categories: [], tags: prefs.hiddenTags });
  // V115-H4 Sorted when the list or the order changes; a keystroke only filters.
  const sorted = $derived.by((): Sections => {
    const s = sortedSections(home.follows ?? [], home.favorites, { live: prefs.liveSort, offline: prefs.offlineSort });
    return { ...s, live: visibleCards(hiddenIn, s.live) };
  });
  const lists = $derived(filterSections(sorted, query));
  // Each section split into live and offline once (only favorites mix them).
  interface Split {
    all: ChannelCard[];
    live: ChannelCard[];
    offline: ChannelCard[];
  }
  const split = (all: ChannelCard[]): Split => ({ all, live: all.filter((c) => c.stream), offline: all.filter((c) => !c.stream) });
  const favSplit = $derived(split(lists.favorites));
  const liveSplit = $derived({ all: lists.live, live: lists.live, offline: [] });
  const offSplit = $derived({ all: lists.offline, live: [], offline: lists.offline });
  const owner = $derived(accounts.list.find((a) => a.userId === home.account));
  const favoriteIds = $derived(prefs.favorites.map((c) => c.id).join());

  // Polls while home shows, and starts over for another account.
  $effect(() => {
    void home.account;
    return untrack(() => home.watch());
  });

  let firstFavorites = true;
  $effect(() => {
    void favoriteIds;
    if (firstFavorites) firstFavorites = false;
    else untrack(() => void home.reloadFavorites());
  });

  function category(game: GameRef) {
    discover.go({ kind: 'category', slug: game.slug, name: game.name });
    ondiscover();
  }

  function tag(t: string) {
    discover.showTag(t);
    if (discover.place.kind === 'category') discover.go({ kind: 'streams' });
    ondiscover();
  }

  function pickAccount(e: MouseEvent) {
    const items: MenuEntry[] = home.able.map((id) => {
      const a = accounts.list.find((x) => x.userId === id)!;
      return { label: a.displayName, avatar: a.avatar, checked: id === home.account, run: () => (home.picked = id) };
    });
    openMenuAt(e, items);
  }

  function sortMenu(e: MouseEvent) {
    openMenuAt(e, sortEntries(prefs, (patch) => void settings.patch('browse', patch)));
  }

  const setLayout = (layout: 'grid' | 'list') => void settings.patch('browse', { layout });
  const byId = (c: ChannelCard) => c.id;
  // V108-N03 Re-read every minute: a planned stream that started drops its line.
  const next = (c: ChannelCard) => nextText(home.next.get(c.id), nowMinute());
  const liveRank = (c: ChannelCard) => streamRank(c);
  const offRank = (c: ChannelCard) => tileRank(c, next(c));
</script>

<!-- V115-H1 Only the cards near the view are built (WindowedGrid). -->
{#snippet channels(s: Split)}
  {#if grid}
    {#if s.live.length}
      <div class="cards">
        <WindowedGrid items={s.live} key={byId} min={250} rowGap={20} colGap={14} rank={liveRank} estimate={250} memo="cards">
          {#snippet item(c)}<StreamCard card={c} {nav} oncategory={category} ontag={tag} />{/snippet}
        </WindowedGrid>
      </div>
    {/if}
    {#if s.offline.length}
      <WindowedGrid items={s.offline} key={byId} min={140} rowGap={10} colGap={10} rank={offRank} estimate={130} memo="tiles">
        {#snippet item(c)}<ChannelTile card={c} {nav} next={next(c)} />{/snippet}
      </WindowedGrid>
    {/if}
  {:else}
    <WindowedGrid items={s.all} key={byId} estimate={36} memo="rows">
      {#snippet item(c)}<ChannelRow card={c} {nav} next={next(c)} />{/snippet}
    </WindowedGrid>
  {/if}
{/snippet}

<div class="home">
  <header>
    <h1>Following</h1>
    {#if owner}
      <button class="account" disabled={home.able.length < 2} onclick={pickAccount}>
        <Avatar src={owner.avatar} name={owner.displayName} size={20} />
        <span class="cap-text">{owner.displayName}</span>
        {#if home.able.length > 1}<Icon name="chevronDown" size={14} />{/if}
      </button>
    {/if}
    <SearchField small width="min(260px, 40%)" placeholder="Search…" label="Search channels" bind:value={query} />
    <span class="grow"></span>
    {#if picked.active}
      <PickedBar {nav} />
    {:else}
      <IconButton icon="checkCheck" label="Select" hint="Pick several channels and open them in one tab." active={picked.selecting} toggle onclick={() => picked.setSelecting(!picked.selecting)} />
      <IconButton icon="sliders" label="Sort" haspopup="menu" hint="Order of live and offline channels." onclick={sortMenu} />
      <IconButton icon="grid" label="Grid" hint="Cards with preview pictures." active={grid} toggle onclick={() => setLayout('grid')} />
      <IconButton icon="list" label="List" hint="One row per channel." active={!grid} toggle onclick={() => setLayout('list')} />
      <IconButton icon="refresh" label="Refresh" hint="Load who you follow again." disabled={home.loading} onclick={() => void home.refresh(true)} />
    {/if}
  </header>

  <div class="scroll" use:keepScroll={'home'}>
    {#if !home.account}
      <div class="note">
        <span>Sign in to see the channels you follow.</span>
        <Button onclick={onsignin}>Sign in</Button>
      </div>
    {:else if home.error}
      <div class="note">
        <span>{home.error}</span>
        <Button onclick={() => void home.refresh(true)}>Try again</Button>
      </div>
    {/if}

    {#if home.account}<RecapsRow follows={home.follows} account={home.account} />{/if}

    {#if lists.favorites.length}
      <section>
        <h2><Icon name="starFilled" size={13} />Favorites</h2>
        {@render channels(favSplit)}
      </section>
    {/if}

    {#if home.follows}
      {#if lists.live.length}
        <section>
          <h2><span class="dot"></span>Live <span class="count">{lists.live.length}</span></h2>
          {@render channels(liveSplit)}
        </section>
      {/if}
      {#if !lists.live.length && lists.offline.length && !query.trim()}
        <div class="quiet">
          <span>No one you follow is live.</span>
          <Button small onclick={ondiscover}>Discover streams</Button>
        </div>
      {/if}
      {#if lists.offline.length}
        <section>
          <button class="fold" aria-expanded={offlineOpen} onclick={() => (offlineOpen = !offlineOpen)}>
            <h2>
              <Icon name={offlineOpen ? 'chevronDown' : 'chevronRight'} size={14} />Offline
              <span class="count">{lists.offline.length}</span>
            </h2>
          </button>
          {#if offlineOpen}{@render channels(offSplit)}{/if}
        </section>
      {/if}
      {#if !lists.live.length && !lists.offline.length && !lists.favorites.length}
        <div class="empty">
          {#if query.trim()}
            Nothing matches “{query.trim()}”.
          {:else}
            <span>You don’t follow anyone yet.</span>
            <Button onclick={ondiscover}>Discover streams</Button>
          {/if}
        </div>
      {/if}
    {:else if home.account && home.loading}
      <Loading cards={grid ? 8 : 0} rows={grid ? 0 : 8} />
    {:else if !home.account && !lists.favorites.length}
      <div class="empty">
        <Icon name="star" size={22} />
        <span>Favorite channels in Discover to keep them here.</span>
      </div>
    {/if}
  </div>
  <Peek />
</div>

<style>
  .home {
    position: relative;
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  header {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 53px;
    padding: 12px 20px;
    border-bottom: 1px solid var(--border);
    container-type: inline-size;
  }
  h1 {
    margin: 0 6px 0 0;
    font-size: 1.05rem;
  }
  .account {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    padding: 0 8px 0 4px;
    background: none;
    border: 1px solid var(--border);
    border-radius: var(--r-control);
    color: var(--text);
    font-size: 0.8rem;
  }
  .account:disabled {
    opacity: 1;
    cursor: default;
  }
  .account:not(:disabled):hover {
    background: var(--surface-hover);
  }
  /* V118-111 As high as the fields and filters beside them. */
  header :global(.icon-btn) {
    width: 28px;
    height: 28px;
  }
  .grow {
    flex: 1;
  }
  .quiet {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 12px;
    padding: 28px 0 8px;
    color: var(--dim);
  }
  .scroll {
    flex: 1;
    overflow-y: auto;
    padding: 8px 20px 72px;
    /* V115-S2 Opaque, like what it sits on: the browser can give the scroller its own layer, so a
       scroll moves pixels instead of repainting (at 100 % scaling too). See-through under a wallpaper. */
    background: var(--page);
  }
  section {
    margin-top: 14px;
  }
  h2 {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0 0 10px;
    font-size: 0.85rem;
    font-weight: 700;
    color: var(--muted);
  }
  .count {
    color: var(--dim);
    font-weight: 600;
  }
  .dot {
    width: 8px;
    height: 8px;
    background: var(--live);
    border-radius: 50%;
  }
  .fold {
    padding: 0;
    background: none;
    border: 0;
    color: inherit;
  }
  .fold:hover h2 {
    color: var(--text);
  }
  /* The live grid (WindowedGrid: 250 px columns, 20/14 gaps) keeps its space above the offline tiles. */
  .cards {
    margin-bottom: 14px;
  }
  .note {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-top: 12px;
    padding: 10px 12px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--r-surface);
    color: var(--muted);
    font-size: 0.85rem;
  }
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 12px;
    padding: 64px 0;
    color: var(--dim);
  }
</style>
