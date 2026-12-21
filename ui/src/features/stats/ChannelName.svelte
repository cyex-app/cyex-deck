<!-- V115-ST20/ST21 A channel in Stats: picture and `showName(login, displayName)`. Rust gives the
     names it keeps; one it has none for is looked up for display, never shown as its id. The
     name cuts off with an ellipsis sideways only, with the whole name as a tooltip. -->
<script lang="ts">
  import Avatar from '../../components/Avatar.svelte';
  import { cutTip } from '../../lib/cutTip';
  import { lookups } from './lookup.svelte';
  import type { ChannelLike } from './who';

  interface Props {
    channel: ChannelLike;
    /** Picture size; 0 for the name only. */
    size?: number;
    strong?: boolean;
  }

  let { channel, size = 24, strong = false }: Props = $props();

  // V115-ST27 With a picture shown, a missing or broken one is looked up too.
  $effect(() => lookups.want([channel], size > 0));

  const label = $derived(lookups.label(channel));
</script>

<span class="who">
  {#if size}<Avatar src={lookups.avatar(channel)} name={label} {size} onfail={lookups.failed} />{/if}
  {#if label}
    <span class="name cap-text clip" class:strong use:cutTip={label}>{label}</span>
  {:else}
    <span class="wait" aria-hidden="true"></span>
  {/if}
</span>

<style>
  .who {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .strong {
    font-weight: 600;
  }
  /* Asking for the name: a quiet bar the size of a short name, so nothing moves much. */
  .wait {
    width: 7em;
    height: 0.7em;
    background: var(--neutral-chip);
    border-radius: var(--r-inner-3);
  }
</style>
