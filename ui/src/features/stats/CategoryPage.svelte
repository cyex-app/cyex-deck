<!-- V115-ST9 One category: totals, months, when, the channels you watched it with. -->
<script lang="ts">
  import EmptyState from '../../components/EmptyState.svelte';
  import { formatNumber } from '../../lib/format';
  import { statsIpc } from '../../ipc/stats';
  import BarList from './BarList.svelte';
  import Bars from './Bars.svelte';
  import Cards from './Cards.svelte';
  import CategoryTile from './CategoryTile.svelte';
  import { formatWatch, monthLabel, monthShort, RANGES, toRange } from './format';
  import Heatmap from './Heatmap.svelte';
  import { categoryName } from './lists';
  import { lookups } from './lookup.svelte';
  import { query } from './query.svelte';
  import { S } from './strings';
  import type { BarRow, Column, StatCard } from './types';
  import { statsPlace } from './view.svelte';

  interface Props {
    name: string | null;
  }

  let { name }: Props = $props();

  const q = query(() => {
    void statsPlace.rev;
    return statsIpc.category(name, toRange(statsPlace.range));
  });
  const c = $derived(q.data);
  const rangeLabel = $derived(RANGES.find((r) => r.value === statsPlace.range)?.label ?? '');

  const cards = $derived.by((): StatCard[] => [
    { label: 'All time', value: formatWatch(c?.allSecs ?? 0) },
    { label: 'In range', value: formatWatch(c?.row.secs ?? 0), tip: rangeLabel },
    { label: 'Channels', value: formatNumber(c?.row.channels ?? 0) },
  ]);
  const months = $derived(
    (c?.months ?? []).map((m): Column => ({ key: m.month, label: monthShort(m.month), value: m.secs, tip: `${monthLabel(m.month)} · ${formatWatch(m.secs)}` })),
  );
  const channels = $derived((c?.channels ?? []).map((r): BarRow => ({ key: r.key, name: r.name, channel: r, secs: r.secs })));
</script>

<div class="st-page st-col">
  <header>
    <span class="art"><CategoryTile {name} size={30} /></span>
    <h2 class="cap-text clip">{categoryName(name)}</h2>
  </header>

  {#if !q.loading && !c}
    <div class="st-empty"><EmptyState icon="grid" text={S.noCategoriesInRange} /></div>
  {:else}
    <Cards {cards} loading={!c} />
    <section>
      <h3 class="st-h">Months</h3>
      <Bars columns={months} label="Watch time per month" allLabels />
    </section>
    <section>
      <h3 class="st-h">{S.heatmap}</h3>
      <Heatmap values={c?.heat ?? []} loading={!c} />
    </section>
    {#if channels.length}
      <section>
        <h3 class="st-h">Channels</h3>
        <BarList rows={channels} onpick={(r) => r.channel && statsPlace.push({ kind: 'channel', key: r.key, name: lookups.label(r.channel) })} />
      </section>
    {/if}
  {/if}
</div>

<style>
  /* V115-ST26 Layout from layout.css. The title row is as tall as a channel page's (40 px art slot). */
  header {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 40px;
  }
  .art {
    display: inline-flex;
    flex: none;
    justify-content: center;
    width: 40px;
  }
  h2 {
    min-width: 0;
    margin: 0;
    overflow: hidden;
    font-size: 1.05rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
