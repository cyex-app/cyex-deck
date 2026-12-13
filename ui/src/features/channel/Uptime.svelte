<!-- V115-S6 The header's live uptime, with its " · " in front. Its own component so the 1 s tick
     redraws this text and nothing else in the header. It ticks only while on screen: a tab out of
     sight or a header hidden by its container holds still; the shared clock (nowSecond) also rests
     while the window is hidden. -->
<script lang="ts">
  import { nowSecond } from '../../lib/clock.svelte';
  import { uptime } from '../player/time';

  let { startedAt }: { startedAt: string } = $props();

  let el = $state<HTMLElement>();
  let seen = $state(true);
  $effect(() => {
    if (!el) return;
    const io = new IntersectionObserver(([e]) => (seen = e.isIntersecting));
    io.observe(el);
    return () => io.disconnect();
  });

  const up = $derived(uptime(startedAt, seen ? nowSecond() : Date.now()));
</script>

<span bind:this={el}>{#if up}{' · '}<span class="up">{up}</span>{/if}</span>

<style>
  .up {
    font-variant-numeric: tabular-nums;
  }
</style>
