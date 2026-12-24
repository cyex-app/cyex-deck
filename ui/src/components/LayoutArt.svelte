<!-- V118-84 A tab layout as a small drawing: its columns, each with its tiles. -->
<script lang="ts">
  import type { ArtColumn } from './menuItems';

  let { columns }: { columns: ArtColumn[] } = $props();
</script>

<span class="art" aria-hidden="true">
  {#each columns as c, i (i)}
    <span class="col" style:flex-grow={c.size}>
      {#each { length: c.rows } as _, r (r)}<span class="tile"></span>{/each}
    </span>
  {/each}
</span>

<style>
  .art,
  .col {
    display: flex;
    gap: 1px;
  }
  .art {
    flex: none;
    width: 34px;
    height: 20px;
  }
  .col {
    flex: 1 1 0;
    flex-direction: column;
    min-width: 0;
  }
  .tile {
    flex: 1;
    min-height: 0;
    background: currentColor;
    border-radius: var(--r-preview-sharp);
    opacity: 0.6;
  }
  @media (forced-colors: active) {
    .tile {
      forced-color-adjust: none;
    }
  }
</style>
