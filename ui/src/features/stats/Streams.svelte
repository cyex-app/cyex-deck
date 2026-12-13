<!-- V115-ST10 Streams with their watched parts and Continue in VOD; the clips you watched. -->
<script lang="ts">
  import Button from '../../components/Button.svelte';
  import EmptyState from '../../components/EmptyState.svelte';
  import Loading from '../../components/Loading.svelte';
  import Segmented from '../../components/Segmented.svelte';
  import Select from '../../components/Select.svelte';
  import WindowedGrid from '../../components/WindowedGrid.svelte';
  import { errorText } from '../../lib/errors';
  import { latest } from '../../lib/latest';
  import { toast } from '../../lib/toast.svelte';
  import { statsIpc, type WatchStreamRow, type WatchStreamSort } from '../../ipc/stats';
  import Clips from './Clips.svelte';
  import { lookups } from './lookup.svelte';
  import { query } from './query.svelte';
  import type { StatsNav } from './resume';
  import StreamRow from './StreamRow.svelte';
  import { S } from './strings';
  import { statsPlace } from './view.svelte';
  import { UNKNOWN } from './who';

  interface Props {
    nav: StatsNav;
  }

  let { nav }: Props = $props();

  const PAGE = 50;
  let show = $state<'streams' | 'clips'>('streams');
  let channel = $state('');
  let sort = $state<WatchStreamSort>('newest');

  const SHOWS = [
    { value: 'streams' as const, label: S.streams },
    { value: 'clips' as const, label: S.clips },
  ];
  const SORTS = [
    { value: 'newest', label: 'Newest' },
    { value: 'mostWatched', label: 'Most watched' },
  ];

  const channels = query(() => {
    void statsPlace.rev;
    return statsIpc.channels({ kind: 'all' });
  });
  $effect(() => lookups.want(channels.data ?? []));
  const channelOptions = $derived([
    { value: '', label: S.allChannels },
    ...(channels.data ?? [])
      .map((c) => ({ value: c.key, label: lookups.label(c) || UNKNOWN }))
      .sort((a, b) => a.label.localeCompare(b.label, undefined, { sensitivity: 'base' })),
  ]);

  let rows = $state.raw<WatchStreamRow[]>([]);
  let total = $state(0);
  let loaded = $state(false);
  let busy = $state(false);
  const seq = latest();

  async function load(from: number) {
    const live = seq.begin();
    busy = true;
    try {
      const list = await statsIpc.streams(channel || null, sort, from, PAGE);
      if (!live()) return;
      rows = from ? [...rows, ...list.rows] : list.rows;
      total = list.total;
      loaded = true;
    } catch (e) {
      if (live()) toast.error(errorText(e, 'read the stats'));
    } finally {
      if (live()) busy = false;
    }
  }

  $effect(() => {
    void statsPlace.rev;
    void channel;
    void sort;
    if (show === 'streams') void load(0);
  });

  const byKey = (r: WatchStreamRow) => r.key;
</script>

<div class="page">
  <div class="tools">
    <Segmented label="Show" options={SHOWS} value={show} onchange={(v) => (show = v)} neutral />
    {#if show === 'streams'}
      <Select label="Channel" width="200px" value={channel} options={channelOptions} onchange={(v) => (channel = v)} />
      <Select label="Sort" width="150px" value={sort} options={SORTS} onchange={(v) => (sort = v as WatchStreamSort)} />
    {/if}
  </div>

  {#if show === 'clips'}
    <Clips {nav} />
  {:else if !loaded}
    <Loading rows={6} />
  {:else if !rows.length}
    <div class="empty"><EmptyState icon="tv" text={S.noStreams} /></div>
  {:else}
    <WindowedGrid items={rows} key={byKey} estimate={72} memo="stats-streams">
      {#snippet item(r)}<StreamRow row={r} {nav} />{/snippet}
    </WindowedGrid>
    {#if rows.length < total}
      <div class="more"><Button disabled={busy} onclick={() => void load(rows.length)}>{S.showMore}</Button></div>
    {/if}
  {/if}
</div>

<style>
  .page {
    max-width: 1000px;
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
  .more {
    display: flex;
    justify-content: center;
    padding: 12px 0;
  }
</style>
