<!-- V115-ST10 A broadcast from 0 to its known end: live parts solid, VOD parts a lighter step,
     the resume point a small tick. -->
<script lang="ts">
  import { tooltip } from '../../components/tooltip.svelte';
  import type { WatchPart, WatchResume } from '../../ipc/stats';
  import { clock } from './format';
  import { segments, tickAt } from './parts';

  interface Props {
    lengthS: number;
    parts: readonly WatchPart[];
    resume: WatchResume | null;
  }

  let { lengthS, parts, resume }: Props = $props();

  const segs = $derived(segments(lengthS, parts));
  const tick = $derived(tickAt(lengthS, parts, resume));
</script>

<div class="bar" role="list" aria-label="Parts watched">
  {#each segs as s, i (i)}
    <span class="seg {s.kind}" role="listitem" style:left="{s.left}%" style:width="{s.width}%" aria-label={s.tip} use:tooltip={{ label: s.tip }}></span>
  {/each}
  {#if tick !== null && resume}
    <span class="tick" style:left="{tick}%" aria-hidden="true" use:tooltip={{ label: `Left off at ${clock(resume.atS)}` }}></span>
  {/if}
</div>

<style>
  .bar {
    position: relative;
    height: 8px;
    background: var(--neutral-chip);
    border-radius: var(--r-hair-2);
  }
  .seg {
    position: absolute;
    top: 0;
    bottom: 0;
    min-width: 2px;
    border-radius: var(--r-hair-2);
  }
  .seg.live {
    background: var(--accent-line);
  }
  .seg.vod {
    background: color-mix(in srgb, var(--accent-line) 50%, var(--surface));
  }
  .tick {
    position: absolute;
    top: -3px;
    bottom: -3px;
    width: 2px;
    margin-left: -1px;
    background: var(--text);
    border-radius: var(--r-hair);
  }
</style>
