<!-- V115-ST6/ST9 A category's box art, or its initials on a neutral tile ("Just Chatting" → "JC")
     while the art is asked for or when there is none. V115-ST17 The art comes from the app's
     own lookup by name (lookup.svelte); the tile keeps its size either way, so nothing moves. -->
<script lang="ts">
  import { initials } from './lists';
  import { lookups } from './lookup.svelte';
  import { imgDecoding } from '../../lib/platform';

  interface Props {
    name: string | null;
    size?: number;
  }

  let { name, size = 24 }: Props = $props();

  $effect(() => lookups.wantArt(name));

  const src = $derived(lookups.art(name));
  /** The picture that failed to load; initials then. */
  let failed = $state('');
  const height = $derived(Math.round(size * 1.33));
</script>

<span class="tile" style:width="{size}px" style:height="{height}px" aria-hidden="true">
  {#if src && failed !== src}
    <img {src} alt="" width={size} height={height} loading="lazy" decoding={imgDecoding()} referrerpolicy="no-referrer" onerror={() => (failed = src)} />
  {:else}
    {initials(name)}
  {/if}
</span>

<style>
  .tile {
    flex: none;
    display: inline-grid;
    place-items: center;
    overflow: hidden;
    background: var(--neutral-chip);
    border-radius: var(--radius-sm, 2px);
    color: var(--muted);
    font-size: 0.62rem;
    font-weight: 700;
    letter-spacing: 0.02em;
    user-select: none;
  }
  img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
</style>
