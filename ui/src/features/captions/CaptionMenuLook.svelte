<script lang="ts">
  import type { CaptionsUI } from './captions.svelte';
  import { tooltip } from '../../components/tooltip.svelte';
  import { t } from './captionText';
  import { clamp, vertical } from './geometry';
  import { boxChange, boxOf } from './look';

  let { cc }: { cc: CaptionsUI } = $props();
  const look = $derived(cc.look);
  const size = $derived(Math.round(look.size*100));
  function bump(delta:number) {
    cc.change({size:clamp((size+delta)/100,.5,3)},true);
  }
</script>

<div class="line">
  {t.size}
  <div class="buttons">
    <button disabled={size<=50} aria-label={t.smaller} use:tooltip={t.smaller} onclick={()=>bump(-10)}>−</button>
    <button class="number" aria-label={t.inherit} use:tooltip={t.inherit} onclick={()=>cc.inherit('size')}>{size}%</button>
    <button disabled={size>=300} aria-label={t.larger} use:tooltip={t.larger} onclick={()=>bump(10)}>+</button>
  </div>
</div>
<div class="label">{t.box}</div>
<div class="buttons">
  {#each (['off','adaptive','solid'] as const) as box}
    <button aria-pressed={boxOf(look)===box} onclick={()=>cc.change(boxChange(look,box))}>{t[box]}</button>
  {/each}
</div>
<div class="label">{t.position}</div>
<div class="buttons">
  {#each t.positions as label,i}
    <button aria-pressed={look.place.y===i/2} onclick={()=>cc.change({place:vertical(look.place,i/2)})}>{label}</button>
  {/each}
</div>
<div class="line">
  <button onclick={()=>{cc.open=false;cc.adjusting=true;}}>{t.adjust}</button>
  <button onclick={()=>cc.inherit('place','size','width')}>{t.reset}</button>
</div>

<style>
  .number {min-width:55px;font-variant-numeric:tabular-nums;}
</style>
