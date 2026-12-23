<script lang="ts">
  import type { CaptionsUI } from './captions.svelte';
  import Segmented from '../../components/Segmented.svelte';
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
<Segmented fill label={t.box} options={(['off','adaptive','solid'] as const).map(value=>({value,label:t[value]}))}
  value={boxOf(look) as 'off'|'adaptive'|'solid'} onchange={box=>cc.change(boxChange(look,box))}/>
<div class="label">{t.position}</div>
<Segmented fill label={t.position} options={t.positions.map((label,i)=>({value:i/2,label}))}
  value={look.place.y} onchange={y=>cc.change({place:vertical(look.place,y)})}/>
<div class="line ends">
  <button onclick={()=>{cc.open=false;cc.adjusting=true;}}>{t.adjust}</button>
  <button onclick={()=>cc.inherit('place','size','width')}>{t.reset}</button>
</div>

<style>
  /* Their words line up with the rows', not their hover. */
  div.ends.line {margin:0 -5px;padding:0 3px;}
  .number {min-width:55px;font-variant-numeric:tabular-nums;}
</style>
