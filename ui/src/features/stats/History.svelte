<!-- V115-ST7 History: a month at a time, days newest first with their channels. -->
<script lang="ts">
  import EmptyState from '../../components/EmptyState.svelte';
  import IconButton from '../../components/IconButton.svelte';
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

<div class="page">
  <div class="stepper">
    <IconButton icon="chevronLeft" label={S.prevMonth} onclick={() => step(-1)} />
    <span class="month">{monthLabel(month)}</span>
    <IconButton icon="chevronRight" label={S.nextMonth} disabled={month >= thisMonth} onclick={() => step(1)} />
  </div>

  {#if q.data && !days.length}
    <div class="empty"><EmptyState icon="history" text={S.monthEmpty(monthLabel(month))} /></div>
  {:else}
    <ol class="days" aria-busy={q.loading}>
      {#each days as d (d.day)}
        <li>
          <button class="day" onclick={() => statsPlace.push({ kind: 'day', day: d.day })}>
            <span class="date">{dayLabel(d.day)}</span>
            <span class="wd">{weekday(d.day)}</span>
            <span class="total">{formatWatch(d.secs)}</span>
            <span class="chips">
              {#each d.channels as c (c.key)}
                <span class="chip"><span class="cap-text">{c.name}</span> <span class="t">{formatWatch(c.secs)}</span></span>
              {/each}
              {#if d.more}<span class="chip more">{moreText(d.more)}</span>{/if}
            </span>
          </button>
        </li>
      {/each}
    </ol>
  {/if}
</div>

<style>
  .page {
    max-width: 960px;
  }
  .stepper {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-bottom: 10px;
  }
  .month {
    min-width: 5.5em;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    text-align: center;
  }
  .empty {
    display: flex;
    padding: 40px 0;
  }
  .days {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .day {
    display: grid;
    grid-template-columns: 88px 92px 76px minmax(0, 1fr);
    align-items: center;
    gap: 10px;
    width: 100%;
    min-height: 36px;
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
  .total,
  .t {
    font-variant-numeric: tabular-nums;
  }
  .wd {
    color: var(--muted);
  }
  .chips {
    display: flex;
    gap: 6px;
    min-width: 0;
    overflow: hidden;
  }
  .chip {
    flex: none;
    max-width: 180px;
    overflow: hidden;
    padding: 1px 6px;
    background: var(--neutral-chip);
    border-radius: var(--radius);
    color: var(--text);
    font-size: 0.78rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .chip .t,
  .more {
    color: var(--muted);
  }
</style>
