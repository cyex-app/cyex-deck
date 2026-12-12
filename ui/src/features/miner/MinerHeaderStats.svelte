<!-- V114-51 The miner's numbers over its pages: channels, live, watching, points, this
     session, uptime. Same card look as the Stats page. -->
<script lang="ts">
  import { onMount } from 'svelte';

  import type { MinerHeader } from '../../ipc/bindings/MinerHeader';
  import { tooltip } from '../../components/tooltip.svelte';
  import { everyShown } from '../../lib/awake';
  import { formatDate, formatNumber, formatTime } from '../../lib/format';
  import { formatUptime, signed, tone } from './uptime';

  let { header }: { header: MinerHeader } = $props();

  // Ticks here only, so the rest of the view stays still.
  let now = $state(Date.now());
  onMount(() => everyShown(() => (now = Date.now()), 60_000));

  const uptime = $derived(header.startedAt == null ? '–' : formatUptime(now - header.startedAt));
  const since = $derived.by(() => {
    if (header.startedAt == null) return '';
    const d = new Date(header.startedAt);
    return `Since ${formatDate(d)} ${formatTime(d)}`;
  });
</script>

<div class="wrap">
<div class="cards">
  <div class="card"><span class="label">Channels</span><b>{formatNumber(header.channels)}</b></div>
  <div class="card"><span class="label">Live</span><b>{formatNumber(header.live)}</b></div>
  <div class="card"><span class="label">Watching</span><b>{formatNumber(header.watching)}</b></div>
  <div class="card"><span class="label">Total points</span><b>{formatNumber(header.totalPoints)}</b></div>
  <div class="card"><span class="label">This session</span><b class={tone(header.sessionGain)}>{signed(header.sessionGain)}</b></div>
  <div class="card" use:tooltip={{ label: since, when: () => since !== '' }}>
    <span class="label">Uptime</span><b>{uptime}</b>
  </div>
</div>
</div>

<style>
  .wrap {
    container-type: inline-size;
    padding: 12px 20px 0;
  }
  .cards {
    display: grid;
    grid-template-columns: repeat(6, minmax(0, 1fr));
    gap: 10px;
    /* As wide as the channel table under it. */
    max-width: 1000px;
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    padding: 8px 12px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }
  .label {
    overflow: hidden;
    color: var(--dim);
    font-size: 0.75rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  b {
    overflow: hidden;
    font-size: 1.05rem;
    font-variant-numeric: tabular-nums;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pos {
    color: var(--green);
  }
  .neg {
    color: var(--red);
  }
  @container (max-width: 640px) {
    .cards {
      grid-template-columns: repeat(3, minmax(0, 1fr));
    }
  }
</style>
