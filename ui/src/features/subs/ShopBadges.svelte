<!-- V116-SG extras 1 and 2: a row of badges (sub badges by months, gift badges by gifts) with the
     one you hold ringed, and a line on the next one. Collapsed by default. -->
<script lang="ts">
  import { tooltip } from '../../components/tooltip.svelte';
  import type { ShopBadge } from '../../ipc/bindings/ShopBadge';

  interface Props {
    title: string;
    line: string;
    badges: ShopBadge[];
    /** Index of the one held; -1 none. */
    held: number;
    /** "3 mo." or "10 gifts" under a badge. */
    unit: (at: number) => string;
  }

  let { title, line, badges, held, unit }: Props = $props();
</script>

<details>
  <summary>{title}</summary>
  <p>{line}</p>
  {#if badges.length}
    <ul>
      {#each badges as b, i (`${b.tier}-${b.at}`)}
        <li class:held={i === held} use:tooltip={b.title || unit(b.at)}>
          <img src={b.image} alt={b.title} width="36" height="36" loading="lazy" />
          <span>{unit(b.at)}</span>
        </li>
      {/each}
    </ul>
  {/if}
</details>

<style>
  details {
    border-top: 1px solid var(--border);
    padding-top: 8px;
  }
  summary {
    cursor: pointer;
    color: var(--muted);
    font-size: 0.8rem;
    font-weight: 600;
  }
  p {
    margin: 6px 0;
    color: var(--muted);
    font-size: 0.85rem;
  }
  ul {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    width: 52px;
    padding: 4px 0;
    border-radius: var(--r-inner-3);
    color: var(--dim);
    font-size: 0.7rem;
    font-variant-numeric: tabular-nums;
  }
  li.held {
    background: var(--surface);
    outline: 1px solid var(--border-strong);
    color: var(--text);
  }
  img {
    width: 36px;
    height: 36px;
    object-fit: contain;
  }
</style>
