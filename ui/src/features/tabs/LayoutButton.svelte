<!-- V119-37 The tab menu's Layout choices one click away: beside Search in the title bar, while the
     tab in front has two tiles or more. The rows and what they do are the menu's own (`layoutEntry`). -->
<script lang="ts">
  import IconButton from '../../components/IconButton.svelte';
  import { menu, menuOwns, openMenuAt } from '../../components/menu.svelte';
  import type { Tab } from '../../ipc/bindings/Tab';
  import { layoutEntry } from './arrange';

  let { tab }: { tab: Tab } = $props();

  const entry = $derived(layoutEntry(tab));

  let box = $state<HTMLElement>();
  const open = $derived(menu.open && menuOwns(box?.firstElementChild ?? null));
</script>

{#if entry?.items}
  {@const rows = entry.items}
  <div class="box" data-layout-button bind:this={box}>
    <IconButton icon="grid" label={entry.label} hint="Arrange this tab’s channels." haspopup="menu" active={open} onclick={(e) => openMenuAt(e, rows)} />
  </div>
{/if}

<style>
  .box {
    display: flex;
  }
</style>
