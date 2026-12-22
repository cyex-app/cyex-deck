<!-- V1061-02 Live, or how far behind it; a click goes back. -->
<script lang="ts">
  import { tooltip } from '../../components/tooltip.svelte';
  import { canGoLive } from './liveEdge';
  import { behindText } from './liveKeys';

  interface Props {
    behind: number | null;
    atLive: boolean;
    /** An ad break is cut out. */
    ad: boolean;
    /** Q21 a The stream is over while rewound. */
    ended: boolean;
    /** V108-P5 The stream didn't load: no live badge, nothing to go to. */
    failed?: boolean;
    /** rd-3 Stuck and reopening: it isn't live, whatever the play head says. */
    stalled?: boolean;
    hint: string;
    /** V111-32 s a press would gain: from DRIFT_GAIN it works while it reads "Live". */
    gain?: number;
    onlive: () => void;
  }

  let { behind, atLive, ad, ended, failed = false, stalled = false, hint, gain = 0, onlive }: Props = $props();

  const live = $derived(!stalled && !failed && (atLive || ad));
  /** V111-32 "Live" but drifted behind the edge: a click still pulls it there. */
  const drift = $derived(live && !ad && canGoLive(true, gain));
  const usable = $derived(!ended && !failed && (!live || drift));
  const secs = $derived(behind === null ? null : Math.round(behind));

  const plural = (n: number, w: string) => `${n} ${w}${n === 1 ? '' : 's'}`;
  /** "42 seconds", "1 minute 12 seconds", "2 hours 3 minutes". */
  function spoken(s: number): string {
    const h = Math.floor(s / 3600);
    const m = Math.floor((s % 3600) / 60);
    if (h) return m ? `${plural(h, 'hour')} ${plural(m, 'minute')}` : plural(h, 'hour');
    if (m) return s % 60 ? `${plural(m, 'minute')} ${plural(s % 60, 'second')}` : plural(m, 'minute');
    return plural(s, 'second');
  }

  const label = $derived(ended ? 'Stream offline' : failed ? 'Not playing' : stalled ? 'Stalled. Go to live' : live ? 'Live' : secs === null ? 'Behind live. Go to live' : `${spoken(secs)} behind. Go to live`);
  // rd-3 Stalled: the behind look (a click goes to live), and it doesn't say "Live".
  const text = $derived(ended ? 'Offline' : failed ? 'Not playing' : stalled ? 'Stalled' : live || secs === null ? 'Live' : behindText(secs));
  const tip = $derived(ended || failed ? '' : live && !drift ? 'Live' : hint ? `Go to live (${hint})` : 'Go to live');
</script>

<button
  class="live-btn"
  class:behind={!live && !ended && !failed}
  class:ended={ended || failed}
  class:drift
  aria-label={drift ? 'Live, a little behind. Go to live' : label}
  aria-disabled={!usable}
  use:tooltip={tip}
  onclick={() => usable && onlive()}
>
  <span class="dot" aria-hidden="true"></span>
  <span class="txt">{text}</span>
</button>

<style>
  .live-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    height: 22px;
    min-width: 60px;
    /* Between play and volume: even room on both sides, so the volume slider opening moves nothing here. */
    margin: 0 4px 0 6px;
    padding: 0 8px;
    border: 0;
    border-radius: var(--r-compact);
    background: transparent;
    color: var(--on-video-dim);
    font-size: 0.75rem;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    cursor: default;
    position: relative;
    transition:
      background-color var(--fast) var(--ease),
      color var(--fast) var(--ease),
      transform 100ms var(--ease);
  }
  /* 32 px to hit, 22 px to see. */
  .live-btn::before {
    content: '';
    position: absolute;
    inset: -5px 0;
  }
  .dot {
    width: 6px;
    height: 6px;
    flex: none;
    box-sizing: border-box;
    border-radius: 50%;
    background: var(--live);
    box-shadow: 0 0 0 1px color-mix(in srgb, var(--on-video) 45%, transparent);
  }
  .behind {
    background: color-mix(in srgb, var(--on-video) 14%, transparent);
    color: var(--on-video);
    cursor: pointer;
  }
  .behind:hover {
    background: color-mix(in srgb, var(--on-video) 22%, transparent);
  }
  /* d-6 Press feedback. */
  .behind:active {
    background: color-mix(in srgb, var(--on-video) 30%, transparent);
    transform: scale(0.97);
  }
  /* V111-32 Still "Live", a click gets closer: only the hover says it works. */
  .drift {
    cursor: pointer;
  }
  .drift:hover {
    background: color-mix(in srgb, var(--on-video) 14%, transparent);
    color: var(--on-video);
  }
  .behind .dot {
    background: transparent;
    border: 1.5px solid var(--on-video-dim);
    box-shadow: none;
  }
  .ended .dot {
    background: var(--on-video-dim);
  }
  /* V108-F58 C2 Forced colours: live and behind differ by a ring; the dot keeps its colour. */
  @media (forced-colors: active) {
    .live-btn {
      border: 1px solid ButtonText;
      color: ButtonText;
    }
    .behind {
      background: ButtonFace;
      border-style: dashed;
    }
    .dot {
      forced-color-adjust: none;
    }
  }
</style>
