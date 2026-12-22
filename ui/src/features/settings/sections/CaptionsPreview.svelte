<script lang="ts">
  import CaptionOverlay from '../../captions/CaptionOverlay.svelte';
  import { t } from '../../captions/captionText';
  import type { Look } from '../../captions/look';
  import Button from '../../../components/Button.svelte';
  import Segmented from '../../../components/Segmented.svelte';

  let {look, onchange}: {look:Look; onchange:(v:Partial<Look>)=>void}=$props();
  let scene=$state(2), adjusting=$state(false);
</script>

<div class="scene" data-scene={scene}>
  <CaptionOverlay {look} {onchange} text={t.preview} light={[1,0,.85,1][scene]}
    {adjusting} close={()=>adjusting=false}/>
</div>
<div class="samples">
  <Segmented label={t.sample} options={t.scenes.map((label,value)=>({value,label}))} value={scene} onchange={v=>scene=v}/>
  <Button small onclick={()=>adjusting=true}>{t.adjust}</Button>
</div>

<style>
  .scene {position:relative;height:clamp(152px,25vh,300px);border-radius:var(--r-control);overflow:hidden;
    --night:color-mix(in srgb,var(--scrim-strong) 95%,var(--on-video));background:var(--on-video);}
  [data-scene="0"] {background:linear-gradient(145deg,var(--on-video-dim),var(--on-video) 65%);}
  [data-scene="1"] {background:linear-gradient(25deg,var(--night),var(--scrim-strong)),var(--scrim-strong);}
  [data-scene="2"] {background:linear-gradient(115deg,var(--night) 40%,transparent 65%),var(--on-video);}
  [data-scene="3"] {background:repeating-linear-gradient(45deg,var(--scrim) 0 9px,transparent 9px 19px),
    repeating-linear-gradient(115deg,var(--on-video) 0 15px,var(--night) 15px 28px);}
  .samples {display:flex;flex-wrap:wrap;align-items:center;justify-content:space-between;gap:8px;margin:6px 0 12px;}
</style>
