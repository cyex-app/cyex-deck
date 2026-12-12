<!-- V114-35 A small line of this channel's points balance over time, in the rewards menu. It
     only shows once there is a history to draw (the app notes a balance at most every 10
     minutes, for 90 days). -->
<script lang="ts">
  import { chatIpc } from '../../ipc/chat';
  import { formatDate, formatNumber } from '../../lib/format';
  import { chartOf, HEIGHT, WIDTH } from './pointsChart';

  let { view, balance }: { view: number; balance: number | null } = $props();

  let samples = $state.raw<[number, number][]>([]);
  $effect(() => {
    const v = view;
    let live = true;
    chatIpc
      .pointsHistory(v)
      .then((s) => live && (samples = s))
      .catch(() => live && (samples = []));
    return () => (live = false);
  });

  const chart = $derived(chartOf(samples, Date.now(), balance));
</script>

{#if chart}
  <figure class="chart">
    <svg viewBox="0 0 {WIDTH} {HEIGHT}" role="img" aria-label="Points balance from {formatDate(new Date(chart.from))} to now, between {formatNumber(chart.lo)} and {formatNumber(chart.hi)}">
      <path d={chart.d} />
    </svg>
    <figcaption>
      <span>{formatDate(new Date(chart.from))}</span>
      <span>{formatNumber(chart.lo)} to {formatNumber(chart.hi)}</span>
    </figcaption>
  </figure>
{/if}

<style>
  .chart {
    margin: 0;
    padding: 6px 10px 2px;
  }
  svg {
    display: block;
    width: 100%;
    height: auto;
  }
  path {
    fill: none;
    stroke: var(--muted);
    stroke-width: 1.5;
    stroke-linejoin: round;
    stroke-linecap: round;
    vector-effect: non-scaling-stroke;
  }
  figcaption {
    display: flex;
    justify-content: space-between;
    color: var(--dim);
    font-size: 0.72rem;
  }
</style>
