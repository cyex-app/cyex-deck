<!-- V115-ST7 The day's 24 hours with each piece in place; VODs and clips a lighter step. -->
<script lang="ts">
  import { tooltip } from '../../components/tooltip.svelte';
  import type { WatchPiece } from '../../ipc/stats';
  import { hourLabel } from './format';
  import { lookups } from './lookup.svelte';
  import { hourMarks, stripPieces } from './strip';
  import { UNKNOWN } from './who';

  interface Props {
    day: string;
    pieces: readonly WatchPiece[];
  }

  let { day, pieces }: Props = $props();

  const who = (p: WatchPiece) => ({ key: p.channel, login: p.login, name: p.name });
  $effect(() => lookups.want(pieces.map(who)));
  const shown = $derived(stripPieces(day, pieces, (p) => lookups.label(who(p)) || UNKNOWN));
  const marks = $derived(hourMarks(day).filter((m) => m.hour % 3 === 0));
</script>

<figure class="strip">
  <div class="track" role="list" aria-label="The day, hour by hour">
    {#each marks as m (m.left)}<span class="mark" style:left="{m.left}%" aria-hidden="true"></span>{/each}
    {#each shown as p (p.key)}
      <span class="piece {p.kind}" role="listitem" style:left="{p.left}%" style:width="{p.width}%" aria-label={p.tip} use:tooltip={{ label: p.tip }}></span>
    {/each}
  </div>
  <div class="axis" aria-hidden="true">
    {#each marks as m (m.left)}<span style:left="{m.left}%">{hourLabel(m.hour)}</span>{/each}
  </div>
</figure>

<style>
  .strip {
    margin: 0;
  }
  .track {
    position: relative;
    height: 28px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--r-hair-3);
    overflow: hidden;
  }
  .mark {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 1px;
    background: var(--border);
  }
  .piece {
    position: absolute;
    top: 4px;
    bottom: 4px;
    min-width: 2px;
    background: var(--accent-line);
    border-radius: var(--r-hair-2);
  }
  .piece.vod,
  .piece.clip {
    background: color-mix(in srgb, var(--accent-line) 50%, var(--surface));
  }
  .piece:hover {
    opacity: 0.75;
  }
  .axis {
    position: relative;
    height: 1.3em;
    margin-top: 3px;
    color: var(--dim);
    font-size: 0.7rem;
    font-variant-numeric: tabular-nums;
  }
  .axis span {
    position: absolute;
    transform: translateX(-50%);
  }
  .axis span:first-child {
    transform: none;
  }
</style>
