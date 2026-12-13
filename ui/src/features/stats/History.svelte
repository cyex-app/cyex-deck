<!-- V115-ST7 History: a month at a time, days newest first with their channels. V115-ST19 One
     aligned list: date, weekday and total in fixed columns, then the channels inline as
     "picture name 2m", wrapping on one baseline. -->
<script lang="ts">
  import EmptyState from '../../components/EmptyState.svelte';
  import IconButton from '../../components/IconButton.svelte';
  import ChannelName from './ChannelName.svelte';
  import { statsIpc } from '../../ipc/stats';
  import { dayLabel, formatWatch, localMonth, monthLabel, shiftMonth, weekday } from './format';
  import { moreText } from './lists';
  import { query } from './query.svelte';
  import { S } from './strings';
  import { statsPlace } from './view.svelte';

  const thisMonth = localMonth(Date.now());
  const month = $derived(statsPlace.month ?? thisMonth);
  const step = (by: number) => (statsPlace.month = shiftMonth(month, by));

  const q = query(() => {
    void statsPlace.rev;
    return statsIpc.history(month);
  });
  const days = $derived(q.data ?? []);
</script>

<div class="st-page st-col">
  <section>
    <div class="st-tools">
      <IconButton icon="chevronLeft" label={S.prevMonth} onclick={() => step(-1)} />
      <span class="month">{monthLabel(month)}</span>
      <IconButton icon="chevronRight" label={S.nextMonth} disabled={month >= thisMonth} onclick={() => step(1)} />
    </div>

    {#if q.data && !days.length}
      <div class="st-empty"><EmptyState icon="history" text={S.monthEmpty(monthLabel(month))} /></div>
    {:else}
      <ol class="st-list" aria-busy={q.loading}>
        {#each days as d (d.day)}
          <li>
            <button class="day" onclick={() => statsPlace.push({ kind: 'day', day: d.day })}>
              <span class="date">{dayLabel(d.day)}</span>
              <span class="wd">{weekday(d.day)}</span>
              <span class="chans">
                {#each d.channels as c (c.key)}
                  <span class="ch"><ChannelName channel={c} size={16} /><span class="t">{formatWatch(c.secs)}</span></span>
                {/each}
                {#if d.more}<span class="ch more">{moreText(d.more)}</span>{/if}
              </span>
              <span class="total">{formatWatch(d.secs)}</span>
            </button>
          </li>
        {/each}
      </ol>
    {/if}
  </section>
</div>

<style>
  /* V115-ST26 Layout from layout.css. A day: date, weekday, its channels (the slack), total on
     the column's right edge. */
  .month {
    min-width: 5.5em;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    text-align: center;
  }
  .day {
    display: grid;
    grid-template-columns: var(--st-date) var(--st-date) minmax(0, 1fr) var(--st-num);
    align-items: start;
    gap: 12px;
    width: 100%;
    min-height: var(--st-row);
    padding: 8px var(--st-row-pad);
    line-height: 20px;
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
  .total,
  .t {
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .total {
    text-align: right;
  }
  .wd {
    color: var(--muted);
  }
  .chans {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0 16px;
    min-width: 0;
  }
  .ch {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    max-width: 240px;
    min-width: 0;
    height: 20px;
  }
  .t,
  .more {
    flex: none;
    color: var(--muted);
  }
</style>
