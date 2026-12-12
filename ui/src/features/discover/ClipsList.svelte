<!-- V114-24 Clips in Discover: a category's top clips by time (24 h to all) and order, or the
     clips Twitch calls trending (no filters there). They play over the window, as in the
     clips manager, and save as MP4 from the card. Signed out, Twitch lists at most 100. -->
<script lang="ts">
  import Button from '../../components/Button.svelte';
  import EmptyState from '../../components/EmptyState.svelte';
  import Loading from '../../components/Loading.svelte';
  import Segmented from '../../components/Segmented.svelte';
  import type { Clip } from '../../ipc/bindings/Clip';
  import type { ClipPeriod } from '../../ipc/bindings/ClipPeriod';
  import type { ClipSort } from '../../ipc/bindings/ClipSort';
  import { discoverIpc } from '../../ipc/browse';
  import { errorText } from '../../lib/errors';
  import ClipGrid from '../channel/ClipGrid.svelte';
  import ContentPlayer from '../streammanager/ContentPlayer.svelte';
  import type { Playing } from '../streammanager/content';

  /** The category; none lists the trending clips. */
  let { slug = null }: { slug?: string | null } = $props();

  const PERIODS = [
    { value: 'day', label: '24h' },
    { value: 'week', label: '7d' },
    { value: 'month', label: '30d' },
    { value: 'all', label: 'All' },
  ] as const;
  const SORTS = [
    { value: 'views', label: 'Top' },
    { value: 'trending', label: 'Trending' },
  ] as const;

  let period = $state<ClipPeriod>('week');
  let sort = $state<ClipSort>('views');
  let clips = $state<Clip[] | null>(null);
  let problem = $state<string | null>(null);
  let playing = $state<Playing | null>(null);
  /** Try again: a new number loads the list once more. */
  let attempt = $state(0);

  $effect(() => {
    const [s, p, o] = [slug, period, sort];
    void attempt;
    let alive = true;
    clips = null;
    problem = null;
    (s ? discoverIpc.categoryClips(s, p, o) : discoverIpc.trendingClips())
      .then((list) => alive && (clips = list))
      .catch((e) => alive && (problem = errorText(e)));
    return () => (alive = false);
  });
</script>

{#if slug}
  <div class="filters">
    <Segmented label="Time" options={PERIODS} value={period} onchange={(v) => (period = v)} />
    <Segmented label="Order" options={SORTS} value={sort} onchange={(v) => (sort = v)} />
  </div>
{/if}
{#if problem}
  <EmptyState icon="alert" text={problem}>
    <Button small onclick={() => attempt++}>Try again</Button>
  </EmptyState>
{:else if !clips}
  <Loading cards={12} kind="media" label="Loading" />
{:else if !clips.length}
  <EmptyState icon="clapper" text="No clips in this time." />
{:else}
  <ClipGrid {clips} showChannel onplay={(clip) => (playing = { kind: 'clip', slug: clip })} />
{/if}
{#if playing}<ContentPlayer what={playing} account={null} onclose={() => (playing = null)} />{/if}

<style>
  .filters {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-bottom: 14px;
  }
</style>
