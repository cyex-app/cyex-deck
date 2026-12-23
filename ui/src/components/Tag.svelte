<!-- A quiet word beside a title or an option ("Coming soon", "Beta"). Not a button. -->
<script lang="ts">
  import { tooltip } from './tooltip.svelte';

  let { label, hint }: { label: string; hint?: string } = $props();
</script>

<span class="tag" use:tooltip={{ label, hint, when: () => !!hint }}>{label}</span>

<style>
  .tag {
    display: inline-flex;
    flex: none;
    align-items: center;
    height: 18px;
    padding: 0 6px;
    background: var(--surface);
    border: 1px solid var(--border-strong);
    border-radius: var(--r-inner-3);
    color: var(--muted);
    font-size: 0.7rem;
    font-weight: 600;
    letter-spacing: normal;
    line-height: 1;
    text-transform: none;
    white-space: nowrap;
  }
</style>
