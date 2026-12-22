<!-- V114-07 Shield Mode is on: a quiet chip (neutral, no accent), who turned it on on hover. -->
<script lang="ts">
  import Icon from '../../components/Icon.svelte';
  import { tooltip } from '../../components/tooltip.svelte';
  import { shieldHint } from './shieldMenu';

  let { by = null }: { by?: string | null } = $props();
</script>

<span class="chip" use:tooltip={{ label: shieldHint(by) }}><Icon name="shield" size={11} />Shield Mode</span>

<style>
  .chip {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 4px;
    height: 20px;
    padding: 0 6px;
    border: 1px solid var(--border);
    border-radius: var(--r-inner-3);
    color: var(--muted);
    font-size: 0.72rem;
    font-weight: 600;
    white-space: nowrap;
  }
</style>
