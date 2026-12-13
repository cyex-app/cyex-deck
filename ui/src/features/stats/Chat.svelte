<!-- V115-ST11 What you say in chat: messages in the range, per day and channel, most used emotes.
     Counts only, never the messages. Per account. -->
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
  const accountOptions = $derived((c?.accounts ?? []).map((a) => ({ value: a.id, label: a.login })));
</script>

<div class="page">
  {#if !on}
    <div class="empty">
      <EmptyState icon="chat" text={S.chatOff}>
        <Button onclick={() => void patchStats({ chat: true })}>{S.turnOn}</Button>
      </EmptyState>
    </div>
  {:else}
    {#if accountOptions.length > 1}
      <div class="tools">
        <Select label={S.account} width="200px" value={c?.account ?? ''} options={accountOptions} onchange={(v) => (picked = v)} />
      </div>
    {/if}

    {#if c && !c.messages && !c.accounts.length}
      <div class="empty"><EmptyState icon="chat" text={S.noMessages} /></div>
    {:else}
      <Cards {cards} loading={!c} />
      {#if days.length}
        <section>
          <h3>{S.perDay}</h3>
          <Bars columns={days} label={S.perDay} />
        </section>
      {/if}
      {#if c?.channels.length}
        <section>
          <h3>{S.perChannel}</h3>
          <ol class="list">
            {#each c.channels as ch (ch.key)}
              <li class="ch">
                <ChannelName channel={ch} size={20} />
                <span class="num">{formatNumber(ch.messages)}</span>
                <span class="num dim">{share(ch.messages, c.messages)}</span>
              </li>
            {/each}
          </ol>
        </section>
      {/if}
      {#if c?.emotes.length}
        <section>
          <h3>{S.topEmotes}</h3>
          <EmoteGrid emotes={c.emotes} />
        </section>
      {/if}
    {/if}
  {/if}
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 20px;
    max-width: 1000px;
  }
  .tools {
    display: flex;
    gap: 8px;
  }
  h3 {
    margin: 0 0 8px;
    color: var(--muted);
    font-size: 0.85rem;
  }
  .empty {
    display: flex;
    padding: 40px 0;
  }
  .list {
    max-width: 560px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .ch {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 72px 44px;
    align-items: center;
    gap: 12px;
    min-height: 34px;
    padding: 4px 8px;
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
