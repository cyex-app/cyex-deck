<!-- V115-ST6/ST9 A category's initials on a neutral tile ("Just Chatting" → "JC"). -->
<script lang="ts">
  import { initials } from './lists';

  interface Props {
    name: string | null;
    size?: number;
  }

  let { name, size = 24 }: Props = $props();
</script>

<span class="tile" style:width="{size}px" style:height="{Math.round(size * 1.33)}px" aria-hidden="true">{initials(name)}</span>

<style>
  .tile {
    flex: none;
    display: inline-grid;
    place-items: center;
    background: var(--neutral-chip);
    border-radius: var(--radius-sm, 2px);
    color: var(--muted);
    font-size: 0.62rem;
    font-weight: 700;
    letter-spacing: 0.02em;
    user-select: none;
  }
</style>
