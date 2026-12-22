<script lang="ts">
  import type { CaptionsUI } from './captions.svelte';
  import { options } from './menuModel';
  import { boxChange } from './look';
  import { t } from './captionText';
  import Segmented from '../../components/Segmented.svelte';
  import ColorField from '../settings/ColorField.svelte';
  import { accurateInstalled } from './onDevice.svelte';
  import { qualities, quality, setQuality } from './preferences';

  let { cc }: {cc:CaptionsUI} = $props();
  const look=$derived(cc.look);
  const sources=$derived(options(cc.caps).sources);
</script>

{#if sources.length>1}
  <div class="label">{t.source}</div>
  <Segmented fill label={t.source} options={sources.map(value=>({value,label:t[value]}))}
    value={look.source} onchange={source=>cc.change({source})}/>
{/if}
{#if cc.caps.onDevice && accurateInstalled()}
  <div class="label">{t.quality}</div>
  <Segmented fill label={t.quality} options={qualities.map(value=>({value,label:t[value]}))}
    value={quality()} onchange={setQuality}/>
  {#if quality()==='accurate'}<p class="hint">{t.accurateHint}</p>{/if}
{/if}
{#each (['width','backOpacity'] as const) as key}
  {@const disabled=key==='backOpacity' && look.contrast==='solid'}
  <label class="range">
    <span>{key==='width'?t.width:t.opacity}</span>
    <output>{Math.round(look[key]*100)}%</output>
    <input type="range" min={key==='width'?20:0} max="100" value={Math.round(look[key]*100)} {disabled}
      oninput={e=>cc.change({[key]:+e.currentTarget.value/100},'drag')} onchange={cc.finish}/>
  </label>
{/each}
<div class="line">
  {t.lines}
  <Segmented label={t.lines} options={[1,2,3].map(value=>({value,label:String(value)}))}
    value={look.maxLines} onchange={maxLines=>cc.change({maxLines})}/>
</div>
{#each (['color','back'] as const) as key}
  {@const label=key==='color'?t.color:t.background}
  <div class="line">{label}<ColorField {label} value={look[key]} onchange={v=>cc.change({...(look.contrast==='solid'?boxChange(look,'custom'):{}),[key]:v})}/></div>
{/each}
<div class="label">{t.outline}</div>
<Segmented fill label={t.outline} options={(['none','thin','thick'] as const).map(value=>({value,label:t[value]}))}
  value={look.outline} onchange={outline=>cc.change({outline})}/>
<hr/>
<button onclick={()=>cc.makeDefault()}>{t.save}</button>
<button onclick={()=>cc.restore()}>{t.restore}</button>

<style>
  .hint {margin:2px 5px 4px;color:var(--muted);font-size:var(--text-sub);line-height:1.35;}
  .range {display:grid;grid-template-columns:1fr auto;gap:6px;padding:4px 6px;}
  output {font-variant-numeric:tabular-nums;}
  input {grid-column:1/-1;width:100%;accent-color:var(--accent-text);}
</style>
