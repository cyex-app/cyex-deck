<!-- V115-ST7 One day: totals, the 24-hour strip, what was watched (per channel and category) and
     the messages sent. -->
<script lang="ts">
  import EmptyState from '../../components/EmptyState.svelte';
  import { formatNumber } from '../../lib/format';
  import { statsIpc } from '../../ipc/stats';
  import Cards from './Cards.svelte';
  import ChannelName from './ChannelName.svelte';
  import DayStrip from './DayStrip.svelte';
  import CategoryTile from './CategoryTile.svelte';
  import { dayLabel, formatWatch, weekday } from './format';
  import { categoryName } from './lists';
  import { lookups } from './lookup.svelte';
  import { query } from './query.svelte';
  import { S } from './strings';
  import { statsPlace } from './view.svelte';

  interface Props {
    day: string;
  }

  let { day }: Props = $props();

  const q = query(() => {
    void statsPlace.rev;
    return statsIpc.day(day);
  });
  const d = $derived(q.data);
  const cards = $derived([
    { label: 'Watched', value: formatWatch(d?.secs ?? 0) },
    { label: 'Channels', value: formatNumber(new Set(d?.groups.map((g) => g.channel) ?? []).size) },
    { label: 'Messages', value: formatNumber(d?.messages ?? 0) },
  ]);
</script>

<div class="st-page st-col">
  <h2 class="title"><span class="date">{dayLabel(day)}</span> <span class="wd">{weekday(day)}</span></h2>
  {#if !q.loading && !d}
    <div class="st-empty"><EmptyState icon="history" text={S.monthEmpty(dayLabel(day))} /></div>
  {:else}
    <Cards {cards} loading={!d} />
    <DayStrip {day} pieces={d?.pieces ?? []} />
    <section>
      <h3 class="st-h">{S.dayPieces}</h3>
      <ol class="st-list">
        {#each d?.groups ?? [] as g, i (`${g.channel}|${g.category}|${i}`)}
          {@const ch = { key: g.channel, login: g.login, name: g.name, avatar: g.avatar }}
          <li>
            <button class="row" onclick={() => statsPlace.push({ kind: 'channel', key: g.channel, name: lookups.label(ch) })}>
              <ChannelName channel={ch} size={24} />
              <span class="cat"><span class="st-art"><CategoryTile name={g.category} size={18} /></span><span class="cut cap-text clip">{categoryName(g.category)}</span></span>
              <span class="t">{formatWatch(g.secs)}</span>
            </button>
          </li>
        {/each}
      </ol>
    </section>
  {/if}
</div>

<style>
  /* V115-ST26 Layout from layout.css. */
  .title {
    margin: 0;
    font-size: 1rem;
  }
  .date {
    font-variant-numeric: tabular-nums;
  }
  .wd {
    color: var(--muted);
    font-weight: 400;
  }
  .row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr) var(--st-num);
    gap: 12px;
    align-items: center;
    width: 100%;
    min-height: var(--st-row);
    padding: 4px var(--st-row-pad);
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
    color: var(--muted);
  }
  .cut {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .t {
    font-variant-numeric: tabular-nums;
    text-align: right;
    white-space: nowrap;
  }
  /* Keep the data columns aligned with the headings. */
  :global([data-corners='rounded']) .row {
    width: calc(100% - 8px);
    margin-inline: 4px;
    padding-inline: calc(var(--st-row-pad) - 4px);
    border-radius: var(--r-inner);
  }
</style>
