<!-- V116-T1 A team's logo, or its initials on a plain tile when it has none or the picture fails. -->
<script lang="ts">
  import { initials } from './teams';

  let { src, name, size = 32 }: { src: string | null; name: string; size?: number } = $props();
  let broken = $state(false);
</script>

<span class="logo" style:width="{size}px" style:height="{size}px" aria-hidden="true">
  {#if src && !broken}
    <img {src} alt="" loading="lazy" onerror={() => (broken = true)} />
  {:else}
    <span class="ini" style:font-size="{Math.round(size * 0.38)}px">{initials(name)}</span>
  {/if}
</span>

<style>
  .logo {
    flex: none;
    display: grid;
    place-items: center;
    overflow: hidden;
    border-radius: var(--r-control);
    background: var(--surface-hover);
    color: var(--muted);
  }
  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .ini {
    font-weight: 700;
    line-height: 1;
  }
</style>
