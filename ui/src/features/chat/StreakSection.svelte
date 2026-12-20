<!-- V114-06 The watch streak in the Bits menu: the count, streams to the next one the account can
     share, whether this stream's step is earned (only when known), a suspended streak's deadline,
     and "Show announcement" to bring back a banner waved off. Signed in to GQL only. -->
<script lang="ts">
  import Icon from '../../components/Icon.svelte';
  import { tooltip } from '../../components/tooltip.svelte';
  import type { StreakStatus } from '../../ipc/bindings/StreakStatus';
  import { subsIpc } from '../../ipc/subs';
  import { errorText } from '../../lib/errors';
  import { formatDate, formatNumber, formatTime } from '../../lib/format';
  import { latest } from '../../lib/latest';
  import { bannerKey, banners, unwave, waved } from './streakBanner.svelte';
  import { announceState, streakCount, streakEarned, streakProgress, streakSuspended } from './streakStatus';

  interface Props {
    account: string;
    login: string;
  }

  let { account, login }: Props = $props();

  let status = $state<StreakStatus | null>(null);
  let error = $state('');
  const reads = latest();

  async function load() {
    const current = reads.begin();
    try {
      const next = await subsIpc.streakStatus(account, login);
      if (current()) {
        status = next;
        error = '';
      }
    } catch (e) {
      if (current()) error = errorText(e);
    }
  }

  $effect(() => {
    const a = account;
    void login;
    status = null;
    error = '';
    void load();
    const off = subsIpc.onStreak((e) => {
      if (e.account === a && (!status?.channelId || e.channelId === status.channelId)) void load();
    });
    return () => {
      reads.cancel();
      void off.then((f) => f());
    };
  });

  const banner = $derived(banners.get(bannerKey(account, login)));
  const announce = $derived(status ? announceState(status, banner, (id) => waved.has(id)) : null);
  const progress = $derived(status ? streakProgress(status, formatNumber) : '');
  const earned = $derived(status ? streakEarned(status) : '');
  const paused = $derived(status ? streakSuspended(status, (d) => `${formatDate(d)} ${formatTime(d, { clock: 'h24' })}`) : '');

  function show() {
    unwave(banner?.id, status?.milestoneId);
  }
</script>

<section class="streak" aria-label="Watch streak">
  <div class="head">
    <span class="zap"><Icon name="zap" size={13} /></span>
    <span class="label">Watch streak</span>
    <span class="count">{status ? streakCount(status.value, formatNumber) : ''}</span>
  </div>
  {#if error && !status}
    <p class="line">{error}</p>
  {:else if status}
    {#if progress}<p class="line" class:ready={status.shareable}>{progress}</p>{/if}
    {#if earned}<p class="line">{earned}</p>{/if}
    {#if paused}<p class="line warn">{paused}</p>{/if}
    {#if announce === 'show'}
      <button
        class="show"
        onclick={show}
        use:tooltip={banner?.held
          ? { label: 'Show announcement', hint: 'Shows once the resub banner is gone.' }
          : { label: 'Show announcement', hint: 'Brings back the banner above the message box.' }}>Show announcement</button
      >
    {:else if announce === 'waiting'}
      <p class="line">Shows after the resub banner</p>
    {/if}
  {/if}
</section>

<style>
  .streak {
    margin-top: 8px;
    padding-top: 8px;
    border-top: 1px solid var(--border);
  }
  .head {
    display: flex;
    align-items: center;
    gap: 6px;
    min-height: 18px;
  }
  .zap {
    display: grid;
    flex: none;
    color: var(--yellow);
  }
  .label {
    flex: 1;
    color: var(--dim);
    font-size: var(--text-label);
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }
  .count {
    font-size: var(--text-hint);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  .line {
    margin: 4px 0 0;
    color: var(--muted);
    font-size: var(--text-hint);
  }
  .line.ready {
    color: var(--text);
    font-weight: 600;
  }
  .line.warn {
    color: var(--text);
  }
  .show {
    height: 26px;
    margin-top: 8px;
    padding: 0 10px;
    background: none;
    border: 1px solid var(--border-strong);
    border-radius: var(--r-control);
    color: var(--text);
    font: inherit;
    font-size: var(--text-hint);
    font-weight: 600;
    transition:
      background var(--fast),
      border-color var(--fast);
  }
  .show:hover {
    background: var(--surface-hover);
    border-color: var(--accent-border);
  }
  .show:active {
    opacity: 0.6;
    transition: none;
  }
</style>
