<!-- V115-ST11 What you say in chat: messages in the range, per day and channel, most used emotes.
     Counts only, never the messages. Per account. V115-ST25 When you chat: weekday × local hour.
     V115-ST26 Layout from layout.css. -->
<script lang="ts">
  import Button from '../../components/Button.svelte';
  import EmptyState from '../../components/EmptyState.svelte';
  import Select from '../../components/Select.svelte';
  import { accounts } from '../../lib/accounts.svelte';
  import { formatNumber } from '../../lib/format';
  import { statsIpc } from '../../ipc/stats';
  import Bars from './Bars.svelte';
  import Cards from './Cards.svelte';
  import ChannelName from './ChannelName.svelte';
  import EmoteGrid from './EmoteGrid.svelte';
  import { dayLabel, plural, share, toRange } from './format';
  import { chatCellTip, chatHeatNote } from './heat';
  import Heatmap from './Heatmap.svelte';
  import { patchStats, statsPrefs } from './prefs.svelte';
  import { query } from './query.svelte';
  import { S } from './strings';
  import type { Column, StatCard } from './types';
  import { statsPlace } from './view.svelte';

  let picked = $state<string | null>(null);
  const on = $derived(statsPrefs().chat);

  const q = query(() => {
    void statsPlace.rev;
    return statsIpc.chat(picked ?? accounts.current?.userId ?? null, toRange(statsPlace.range));
  });
  const c = $derived(q.data);

  const cards = $derived.by((): StatCard[] => [
    { label: S.messagesInRange, value: formatNumber(c?.messages ?? 0) },
    { label: S.channelsChatted, value: formatNumber(c?.channels.length ?? 0) },
    {
      label: S.busiestDay,
      value: c?.busiest ? dayLabel(c.busiest.day) : '-',
      sub: c?.busiest ? plural(c.busiest.messages, 'message') : undefined,
    },
  ]);
  const days = $derived(
    (c?.days ?? []).map((d): Column => ({ key: d.day, label: dayLabel(d.day).slice(5), value: d.messages, tip: `${dayLabel(d.day)} · ${plural(d.messages, 'message')}` })),
  );
  const heatNote = $derived(c ? chatHeatNote(c) : null);
  const accountOptions = $derived((c?.accounts ?? []).map((a) => ({ value: a.id, label: a.login })));
</script>

<div class="st-page st-col">
  {#if !on}
    <div class="st-empty">
      <EmptyState icon="chat" text={S.chatOff}>
        <Button onclick={() => void patchStats({ chat: true })}>{S.turnOn}</Button>
      </EmptyState>
    </div>
  {:else}
    {#if accountOptions.length > 1}
      <div class="st-tools">
        <Select label={S.account} width="200px" value={c?.account ?? ''} options={accountOptions} onchange={(v) => (picked = v)} />
      </div>
    {/if}

    {#if c && !c.messages && !c.accounts.length}
      <div class="st-empty"><EmptyState icon="chat" text={S.noMessages} /></div>
    {:else}
      <Cards {cards} loading={!c} />
      {#if days.length}
        <section>
          <h3 class="st-h">{S.perDay}</h3>
          <Bars columns={days} label={S.perDay} />
        </section>
      {/if}
      <section>
        <h3 class="st-h">{S.chatHeatmap}</h3>
        <Heatmap values={c?.heat ?? []} loading={!c} label={S.chatHeatmap} tip={chatCellTip} />
        {#if heatNote}<p class="st-note">{heatNote}</p>{/if}
      </section>
      {#if c?.channels.length}
        <section>
          <h3 class="st-h">{S.perChannel}</h3>
          <ol class="st-list">
            {#each c.channels as ch (ch.key)}
              <li class="ch">
                <ChannelName channel={ch} size={24} />
                <span class="num">{formatNumber(ch.messages)}</span>
                <span class="num dim">{share(ch.messages, c.messages)}</span>
              </li>
            {/each}
          </ol>
        </section>
      {/if}
      {#if c?.emotes.length}
        <section>
          <h3 class="st-h">{S.topEmotes}</h3>
          <EmoteGrid emotes={c.emotes} />
        </section>
      {/if}
    {/if}
  {/if}
</div>

<style>
  .ch {
    display: grid;
    grid-template-columns: minmax(0, 1fr) var(--st-num) var(--st-share);
    align-items: center;
    gap: 12px;
    min-height: var(--st-row);
    padding: 4px var(--st-row-pad);
    border-bottom: 1px solid var(--border);
    font-size: 0.85rem;
  }
  .num {
    font-variant-numeric: tabular-nums;
    text-align: right;
    white-space: nowrap;
  }
  .dim {
    color: var(--dim);
  }
</style>
