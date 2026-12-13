<!-- V114-24 Clips in Discover: a category's top clips by time (24 h to all) and order, or the
     clips Twitch calls trending (no filters there). They play over the window, as in the
     clips manager, and save as MP4 from the card. Signed out, Twitch lists at most 100.
     V115-08 The list and the time and order picked are kept for the session (cache.svelte.ts). -->
<script lang="ts">
  import { untrack } from 'svelte';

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
  import { clipChoice, keepClipChoice, keepPage, keptPage, newPage } from './cache.svelte';
  import { refreshInPlace } from './listCache';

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

  // svelte-ignore state_referenced_locally
  const where = slug ?? '';
  const choice = clipChoice(where);
  /** The scroll spot: one per category (or trending), whatever the time and order. */
  const spot = `clips ${where}`;
  const keyOf = (p: ClipPeriod, o: ClipSort) => `${spot} ${p} ${o}`;

  let period = $state<ClipPeriod>(choice.period);
  let sort = $state<ClipSort>(choice.sort);
  // V115-08 There before the first paint when kept, so the spot lands at once.
  const kept = keptPage<Clip[]>(keyOf(choice.period, choice.sort))?.value ?? null;
  let clips = $state.raw<Clip[] | null>(kept);
  if (!kept) newPage(spot);
  let problem = $state<string | null>(null);
  let playing = $state<Playing | null>(null);
  /** Try again: a new number loads the list once more. */
  let attempt = $state(0);
  /** The time and order on screen: picking others loads from Twitch, as before. */
  let shownKey = keyOf(choice.period, choice.sort);

  $effect(() => {
    const [s, p, o] = [slug, period, sort];
    void attempt;
    let alive = true;
    const key = keyOf(p, o);
    keepClipChoice(where, { period: p, sort: o });
    problem = null;
    const load = () => (s ? discoverIpc.categoryClips(s, p, o) : discoverIpc.trendingClips());
    const picked = key !== shownKey;
    shownKey = key;
    const have = picked ? undefined : untrack(() => keptPage<Clip[]>(key));
    if (have) {
      // V115-08 Kept: as it was; stale, the clips listed are brought up to date in place.
      clips = have.value;
      if (!have.fresh) {
        load()
          .then((list) => {
            if (!alive || !clips) return;
            clips = refreshInPlace(clips, list, (c) => c.slug);
            keepPage(key, spot, clips);
          })
          .catch(() => {});
      }
      return () => (alive = false);
    }
    clips = null;
    load()
      .then((list) => {
        if (!alive) return;
        clips = list;
        keepPage(key, spot, list);
      })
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
