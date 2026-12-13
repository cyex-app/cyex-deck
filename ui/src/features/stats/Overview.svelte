<!-- V115-ST6 Overview: the five totals, when you watch, top channels and categories, recent days. -->
<script lang="ts">
  import Button from '../../components/Button.svelte';
  import EmptyState from '../../components/EmptyState.svelte';
  import { statsIpc } from '../../ipc/stats';
  import Bars from './BarList.svelte';
  import Cards from './Cards.svelte';
  import ChannelName from './ChannelName.svelte';
  import { dayLabel, formatWatch, RANGES, share, sinceTip, toRange, weekday } from './format';
  import Heatmap from './Heatmap.svelte';
  import { categoryName } from './lists';
  import { lookups } from './lookup.svelte';
  import { query } from './query.svelte';
  import { S } from './strings';
  import type { BarRow, StatCard } from './types';
  import { statsPlace } from './view.svelte';

  interface Props {
    since: string | null;
  }

  let { since }: Props = $props();

  const q = query(() => {
    void statsPlace.rev;
    return statsIpc.overview(toRange(statsPlace.range));
  });
  const o = $derived(q.data);

  const cards = $derived.by((): StatCard[] => {
    const now = Date.now();
    const t = o?.totals;
    const values = { today: t?.today, days7: t?.days7, days30: t?.days30, year: t?.year, all: t?.all };
    return RANGES.map((r) => ({ label: r.label, value: formatWatch(values[r.value] ?? 0), tip: sinceTip(r.value, now, since) }));
  });

  const channels = $derived(
    (o?.channels ?? []).map((c): BarRow => ({ key: c.key, name: c.name, channel: c, secs: c.secs, share: share(c.secs, o?.rangeSecs ?? 0) })),
  );
  const categories = $derived(
    (o?.categories ?? []).map((c): BarRow => ({ key: c.name ?? '', name: categoryName(c.name), category: c.name, secs: c.secs })),
  );
  const openChannel = (r: BarRow) => r.channel && statsPlace.push({ kind: 'channel', key: r.key, name: lookups.label(r.channel) });
  const empty = $derived(!!o && o.totals.all === 0);
</script>

<div class="page">
  <Cards {cards} loading={!o} />

  {#if empty}
    <div class="empty"><EmptyState icon="chartBar" text={S.overviewEmpty} /></div>
  {:else}
    <section>
      <h2>{S.heatmap}</h2>
      <Heatmap values={o?.heat ?? []} loading={!o} />
      {#if o && !o.rangeSecs}<p class="note">{S.emptyRange}</p>{/if}
    </section>

    <div class="two">
      <section>
        <header>
          <h2>{S.topChannels}</h2>
          <Button variant="link" onclick={() => statsPlace.go('channels')}>{S.allChannels}</Button>
        </header>
        <Bars rows={channels} loading={o ? 0 : 5} onpick={openChannel} />
      </section>
      <section>
        <header>
          <h2>{S.topCategories}</h2>
          <Button variant="link" onclick={() => statsPlace.go('categories')}>{S.allCategories}</Button>
        </header>
        <Bars rows={categories} loading={o ? 0 : 5} onpick={(r) => statsPlace.push({ kind: 'category', name: r.key || null })} />
      </section>
    </div>

    {#if o?.days.length}
      <section>
        <h2>{S.recentDays}</h2>
        <ol class="days">
          {#each o.days as d (d.day)}
            <li>
              <button class="day" onclick={() => statsPlace.push({ kind: 'day', day: d.day })}>
                <span class="date">{dayLabel(d.day)}</span>
                <span class="wd">{weekday(d.day)}</span>
                <span class="total">{formatWatch(d.secs)}</span>
                <span class="top">{#if d.channels[0]}<ChannelName channel={d.channels[0]} size={18} />{/if}</span>
              </button>
            </li>
          {/each}
        </ol>
      </section>
    {/if}
  {/if}
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 22px;
    max-width: 1100px;
  }
  section {
    min-width: 0;
  }
  header {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 10px;
  }
  h2 {
    margin: 0 0 8px;
    color: var(--muted);
    font-size: 0.85rem;
  }
  .two {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(320px, 1fr));
    gap: 22px 28px;
  }
  .note {
    margin: 6px 0 0;
    color: var(--dim);
    font-size: 0.82rem;
  }
  .empty {
    display: flex;
    padding: 40px 0;
  }
  .days {
    margin: 0;
    padding: 0;
    list-style: none;
    max-width: 640px;
  }
  .day {
    display: grid;
    grid-template-columns: 84px 84px 64px minmax(0, 1fr);
    align-items: center;
    gap: 12px;
    width: 100%;
    min-height: 34px;
    padding: 4px 8px;
    background: none;
    border: none;
    border-bottom: 1px solid var(--border);
    border-radius: 0;
    color: var(--text);
    font: inherit;
    font-size: 0.85rem;
    text-align: left;
  }
  .day:hover {
    background: var(--row-hover);
  }
  .day:focus-visible {
    outline-offset: -2px;
  }
  .date,
  .total {
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .total {
    text-align: right;
  }
  .wd,
  .top {
    color: var(--muted);
  }
  .top {
    min-width: 0;
  }
</style>
