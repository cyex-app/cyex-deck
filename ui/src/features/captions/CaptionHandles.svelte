<script lang="ts">
  import { t } from './captionText';
  import { tooltip } from '../../components/tooltip.svelte';
  const grips = ['nw','ne','w','e','sw','se'] as const;
</script>

{#each grips as grip}
  <span aria-hidden="true" data-grip={grip} class={grip} use:tooltip={t.handle}></span>
{/each}

<style>
  span { position:absolute; width:16px; height:16px; display:grid; place-items:center; cursor:ew-resize; }
  span::after { content:''; width:6px; height:6px; background:var(--text); border:1px solid var(--bg); border-radius:var(--radius); }
  .w,.e { top:calc(50% - 8px); }
  .nw,.ne { top:0; }
  .se,.sw { bottom:0; }
  .nw,.w,.sw { left:0; }
  .ne,.e,.se { right:0; }
  .nw,.se { cursor:nwse-resize; }
  .ne,.sw { cursor:nesw-resize; }
</style>
