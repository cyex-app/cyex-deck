<!-- V114-52 The bets of this session, newest first: what was bet on, and how it went.
     Kept in memory by Rust, not saved. -->
<script lang="ts">
  import { onMount } from 'svelte';

  import Button from '../../components/Button.svelte';
  import EmptyState from '../../components/EmptyState.svelte';
  import { formatNumber, formatStamp, formatTime } from '../../lib/format';
  import { settings } from '../../lib/settings.svelte';
  import { PAGE, chip, cut, summary } from './bets';
  import { miner } from './miner.svelte';

  let { onsettings }: { /** Opens Settings → Miner. */ onsettings: () => void } = $props();

  const on = $derived(settings.v.miner.bets.enabled);
  let shown = $state(PAGE);
  const rows = $derived(cut(miner.bets, shown));

  onMount(() => {
    let off: (() => void) | undefined;
    let gone = false;
    void miner.watchBets().then((un) => (gone ? un() : (off = un)));
    return () => {
      gone = true;
      off?.();
    };
  });
</script>

<div class="bets">
  {#if !miner.bets.length}
    <div class="none">
      <EmptyState icon="activity" text={on ? 'No bets yet this session. They show up here as the miner places them.' : 'Bets are off.'}>
        {#if !on}<Button small onclick={onsettings}>Bet settings</Button>{/if}
      </EmptyState>
    </div>
  {:else}
    <p class="sum">{summary(miner.bets)}</p>
    <ul>
      {#each rows as b (b.eventId + b.channelId)}
        {@const c = chip(b)}
        <li>
          <time title={formatStamp(b.at)}>{formatTime(new Date(b.at))}</time>
          <span class="what">
            <b>{b.channel}</b>
            <span class="title">{b.title}</span>
            <span class="pick">Bet {formatNumber(b.points)} on “{b.outcome}”</span>
          </span>
          <span class="chip {c.tone}">{c.text}</span>
        </li>
      {/each}
    </ul>
    {#if miner.bets.length > PAGE}
      <div class="more">
        {#if shown < miner.bets.length}<Button small variant="ghost" onclick={() => (shown += PAGE)}>Show {Math.min(PAGE, miner.bets.length - shown)} more</Button>{/if}
        {#if shown > PAGE}<Button small variant="ghost" onclick={() => (shown = PAGE)}>Show fewer</Button>{/if}
      </div>
    {/if}
  {/if}
  {#if on}<p class="note">Bets are placed on live channels in your list, up to 50 at a time.</p>{/if}
</div>

<style>
  .bets {
    max-width: 760px;
    font-size: 0.85rem;
  }
  .none {
    display: flex;
    padding: 24px 0;
  }
  .sum {
    margin: 0 0 8px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    align-items: baseline;
    gap: 12px;
    padding: 6px 0;
    border-bottom: 1px solid var(--border);
  }
  time {
    flex: none;
    color: var(--dim);
    font-variant-numeric: tabular-nums;
  }
  .what {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-wrap: wrap;
    column-gap: 8px;
  }
  .title {
    overflow-wrap: anywhere;
  }
  .pick {
    flex-basis: 100%;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
    overflow-wrap: anywhere;
  }
  .chip {
    flex: none;
    padding: 1px 8px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    color: var(--muted);
    font-size: 0.78rem;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .chip.pos {
    color: var(--green);
  }
  .chip.neg {
    color: var(--red);
  }
  .more {
    display: flex;
    gap: 6px;
    margin-top: 8px;
  }
  .note {
    margin: 12px 0 0;
    color: var(--dim);
    font-size: 0.8rem;
  }
</style>
