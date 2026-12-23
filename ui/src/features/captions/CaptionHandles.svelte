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
  /* V118-41 Small, and in the box's very corner: clear of the text. The place to grab stays 16 px. */
  span::after { content:''; width:4px; height:4px; background:#fff; border-radius:50%; box-shadow:0 0 0 1px rgba(0,0,0,.6); }
  .nw,.w,.sw { justify-items:start; padding-left:2px; }
  .ne,.e,.se { justify-items:end; padding-right:2px; }
  .nw,.ne { align-items:start; padding-top:2px; }
  .sw,.se { align-items:end; padding-bottom:2px; }
  .w,.e { top:calc(50% - 8px); }
  .nw,.ne { top:0; }
  .se,.sw { bottom:0; }
  .nw,.w,.sw { left:0; }
  .ne,.e,.se { right:0; }
  .nw,.se { cursor:nwse-resize; }
  .ne,.sw { cursor:nesw-resize; }
</style>
