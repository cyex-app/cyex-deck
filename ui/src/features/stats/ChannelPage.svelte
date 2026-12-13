<!-- V115-ST8 One channel: totals, months, when, categories, streams with their parts, chat. -->
<script lang="ts">
  import Button from '../../components/Button.svelte';
  import EmptyState from '../../components/EmptyState.svelte';
  import IconButton from '../../components/IconButton.svelte';
  import { openMenuAt } from '../../components/menu.svelte';
  import { formatNumber } from '../../lib/format';
  import { errorText } from '../../lib/errors';
  import { toast } from '../../lib/toast.svelte';
  import { statsIpc } from '../../ipc/stats';
  import BarList from './BarList.svelte';
  import Bars from './Bars.svelte';
  import Cards from './Cards.svelte';
  import ChannelName from './ChannelName.svelte';
  import { dayLabel, formatWatch, monthLabel, monthShort, plural, RANGES, toRange } from './format';
  import Heatmap from './Heatmap.svelte';
  import { categoryName } from './lists';
  import { lookups } from './lookup.svelte';
  import { exclude } from './prefs.svelte';
  import { query } from './query.svelte';
  import { openChannelTab, type StatsNav } from './resume';
  import StreamRow from './StreamRow.svelte';
  import { S } from './strings';
  import type { BarRow, Column, StatCard } from './types';
  import { statsPlace } from './view.svelte';

  interface Props {
    key: string;
    name: string;
    nav: StatsNav;
    /** Read-only (stats off): no "Don't count". */
    on: boolean;
  }

  let { key, name, nav, on }: Props = $props();

  const q = query(() => {
    void statsPlace.rev;
    return statsIpc.channel(key, toRange(statsPlace.range));
  });
  const c = $derived(q.data);
  /** Rust's names once read; until then the name the link came with. */
  const channel = $derived(c?.row ?? { key, login: '', name, avatar: null });
  const shownName = $derived(lookups.label(channel) || name);
  const rangeLabel = $derived(RANGES.find((r) => r.value === statsPlace.range)?.label ?? '');

  const cards = $derived.by((): StatCard[] => [
    { label: 'All time', value: formatWatch(c?.allSecs ?? 0) },
    { label: 'In range', value: formatWatch(c?.rangeSecs ?? 0), tip: rangeLabel },
    { label: 'Live', value: formatWatch(c?.liveSecs ?? 0) },
    { label: 'VODs', value: formatWatch(c?.vodSecs ?? 0) },
    { label: 'Clips', value: formatWatch(c?.clipSecs ?? 0) },
    { label: 'Days watched', value: formatNumber(c?.days ?? 0) },
    {
      label: 'Longest stretch',
      value: c?.longest ? formatWatch(c.longest.secs) : '-',
      sub: c?.longest ? `on ${dayLabel(c.longest.day)}` : undefined,
    },
    { label: 'First watched', value: c?.firstDay ? dayLabel(c.firstDay) : '-' },
  ]);

  const months = $derived(
    (c?.months ?? []).map((m): Column => ({ key: m.month, label: monthShort(m.month), value: m.secs, tip: `${monthLabel(m.month)} · ${formatWatch(m.secs)}` })),
  );
  const categories = $derived(
    (c?.categories ?? []).map((g): BarRow => ({ key: g.name ?? '', name: categoryName(g.name), category: g.name, secs: g.secs })),
  );

  function more(e: MouseEvent) {
    const row = c?.row;
    openMenuAt(e, [
      {
        label: S.dontCount,
        icon: 'eyeOff',
        disabled: !on || key.startsWith('@'),
        run: () => row && void exclude({ id: row.key, login: lookups.login(row), name: row.name || lookups.label(row) }),
      },
      { label: S.deleteChannel, icon: 'trash', danger: true, confirm: S.clickToDelete, run: () => void remove() },
    ]);
  }

  async function remove() {
    try {
      await statsIpc.remove({ kind: 'channel', key });
      toast.success(S.deleted);
      statsPlace.back();
      statsPlace.changed();
    } catch (e) {
      toast.error(errorText(e, 'delete the stats'));
    }
  }
</script>

<div class="st-page st-col">
  <header>
    <h2><ChannelName {channel} size={40} strong /></h2>
    <span class="grow"></span>
    <Button icon="tv" onclick={() => void openChannelTab(nav, { key, login: lookups.login(channel), name: shownName })}>{S.openChannel}</Button>
    <IconButton icon="more" label={S.moreActions} haspopup="menu" onclick={more} />
  </header>

  {#if !q.loading && !c}
    <div class="st-empty"><EmptyState icon="users" text={S.noChannelsInRange} /></div>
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

    <!-- V115-ST26 Categories and chat side by side (stacked in a narrow column); either alone spans it. -->
    {#if categories.length || c?.chat.length}
      <div class:st-two={!!(categories.length && c?.chat.length)}>
        {#if categories.length}
          <section>
            <h3 class="st-h">Categories</h3>
            <BarList rows={categories} onpick={(r) => statsPlace.push({ kind: 'category', name: r.key || null })} />
          </section>
        {/if}
        {#if c?.chat.length}
          <section>
            <h3 class="st-h">Chat</h3>
            <ol class="st-list">
              {#each c.chat as a (a.account)}
                <li class="acct"><span class="who cap-text clip">{a.login}</span><span class="num">{plural(a.messages, 'message')}</span></li>
              {/each}
            </ol>
          </section>
        {/if}
      </div>
    {/if}

    {#if c?.streams.length}
      <section>
        <h3 class="st-h">{S.streams}</h3>
        <ol class="st-list">
          {#each c.streams as s (s.key)}<li><StreamRow row={s} {nav} /></li>{/each}
        </ol>
      </section>
    {/if}
  {/if}
</div>

<style>
  /* V115-ST26 Layout from layout.css. */
  header {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  h2 {
    flex: 0 1 auto;
    min-width: 0;
    margin: 0;
    font-size: 1.05rem;
  }
  .grow {
    flex: 1;
  }
  .acct {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
    gap: 12px;
    min-height: var(--st-row);
    padding: 4px var(--st-row-pad);
    border-bottom: 1px solid var(--border);
    font-size: 0.85rem;
  }
  .who {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .num {
    flex: none;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
</style>
