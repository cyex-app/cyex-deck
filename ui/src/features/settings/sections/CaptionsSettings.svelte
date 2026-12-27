<script lang="ts">
  import { onDestroy } from 'svelte';
  import Button from '../../../components/Button.svelte';
  import Row from '../../../components/Row.svelte';
  import Select from '../../../components/Select.svelte';
  import NumberField from '../../../components/NumberField.svelte';
  import { formatBytes } from '../../../lib/format';
  import { tooltip } from '../../../components/tooltip.svelte';
  import { caveat, t, language } from '../../captions/captionText';
  import { boxChange, boxes, boxOf, defaults, type Box, type Look } from '../../captions/look';
  import { options } from '../../captions/menuModel';
  import type { CaptionCapabilities } from '../../captions/contract';
  import ColorField from '../ColorField.svelte';
  import FontPicker from '../FontPicker.svelte';
  import SectionHead from '../SectionHead.svelte';
  import CaptionModels from './CaptionModels.svelte';
  import CaptionsPreview from './CaptionsPreview.svelte';
  import { accurateMissing, accurateOffered } from '../../captions/onDevice.svelte';
  import { qualities, quality, setQuality, type Quality } from '../../captions/preferences';

  let { look: saved, caps, onchange: commit }: { look:Look; caps:CaptionCapabilities; onchange:(v:Partial<Look>)=>void }=$props();
  const offered=$derived(options(caps));
  let pending=$state.raw<Partial<Look>>();
  const look=$derived(pending ? {...saved,...pending} : saved);
  let timer: ReturnType<typeof setTimeout> | undefined;
  function flush() {
    clearTimeout(timer);
    const changes=pending;
    pending=undefined;
    if(changes) commit(changes);
  }
  function onchange(change:Partial<Look>, repeat=false) {
    clearTimeout(timer);
    pending={...pending,...change};
    if(repeat) timer=setTimeout(flush,300);
    else flush();
  }
  onDestroy(flush);
  const choices=(values:(keyof typeof t)[])=>values.map(value=>({value,label:String(t[value])}));
</script>

<SectionHead title={t.title} level={2} page="captions" tag={{ label: t.beta, hint: t.betaHint }} setting="general.captions">{t.defaultHint}</SectionHead>
<CaptionsPreview {look} {onchange}/>
{#if offered.sources.length>1 || (!offered.disabled && accurateOffered()) || offered.language || offered.translate}<SectionHead title={t.languageHead}/>{/if}
{#if offered.sources.length>1}
  <Row label={t.source}>
    <Select width="200px" label={t.source} options={choices(offered.sources)} value={look.source} onchange={v=>onchange({source:v as Look['source']})}/>
  </Row>
{/if}
{#if !offered.disabled && accurateOffered()}
  <Row label={t.quality} hint={quality()!=='accurate' ? undefined : accurateMissing() ? t.accurateLater(formatBytes(accurateMissing())) : t.accurateHint} setting="general.captions">
    <Select width="200px" label={t.quality} options={qualities.map(value=>({value,label:t[value]}))} value={quality()}
      onchange={v=>setQuality(v as Quality)}/>
  </Row>
{/if}
{#if offered.language}
  <Row label={t.spoken} hint={caveat(look.spoken) || undefined}>
    <Select width="200px" label={t.spoken} options={['auto',...caps.languages].map(value=>({value,label:language(value)}))}
      value={look.spoken} onchange={spoken=>onchange({spoken})}/>
  </Row>
{/if}
{#if offered.translate}
  <Row label={t.show}>
    <Select width="200px" label={t.show} options={choices(['original','en'])} value={look.show} onchange={v=>onchange({show:v as Look['show']})}/>
  </Row>
{/if}
<SectionHead title={t.placeHead}/>
<Row label={t.position}>
  <div class="anchors">
    {#each t.anchor as label,i}
      {@const x=i%3/2}
      {@const y=Math.floor(i/3)/2}
      <button aria-label={label} use:tooltip={label} aria-pressed={look.place.x===x && look.place.y===y}
        onclick={()=>onchange({place:{x,y}})}></button>
    {/each}
  </div>
</Row>
{#each (['width','size','maxLines'] as const) as key}
  {@const label=key==='maxLines'?t.lines:t[key]}
  {@const lines=key==='maxLines'}
  <Row {label}>
    <NumberField {label} steppers value={Math.round(look[key]*(lines?1:100))}
      min={lines?1:key==='size'?50:20} max={lines?3:key==='size'?300:100}
      unit={lines?'':'%'} onchange={v=>onchange({[key]:lines?v:v/100},true)}/>
  </Row>
{/each}
<Row label={t.align}>
  <Select width="200px" label={t.align} options={choices(['start','center','end'])} value={look.align} onchange={v=>onchange({align:v as Look['align']})}/>
</Row>
<SectionHead title={t.textHead}/>
<Row label={t.font}>
  <FontPicker label={t.captionFont} value={look.font==='app'?'':look.font} onpick={v=>onchange({font:v||'app'})}/>
</Row>
<Row label={t.weight}>
  <Select width="200px" label={t.weight} value={String(look.weight)} options={['400','600','700'].map((value,i)=>({value,label:t.weightNames[i]}))}
    onchange={v=>onchange({weight:Number(v)})}/>
</Row>
<Row label={t.outline}>
  <Select width="200px" label={t.outline} options={choices(['none','thin','thick'])} value={look.outline} onchange={v=>onchange({outline:v as Look['outline']})}/>
</Row>
<Row label={t.box}>
  <Select width="200px" label={t.box} options={choices([...boxes])} value={boxOf(look)} onchange={v=>onchange(boxChange(look,v as Box))}/>
</Row>
{#if look.contrast!=='solid'}
  {#each (['color','back'] as const) as key}
    {@const label=key==='color'?t.color:t.background}
    <Row {label}><ColorField {label} value={look[key]} onchange={v=>onchange({[key]:v})}/></Row>
  {/each}
  <Row label={t.opacity}>
    <NumberField label={t.opacity} steppers value={Math.round(look.backOpacity*100)} min={0} max={100} unit="%"
      onchange={v=>onchange({backOpacity:v/100},true)}/>
  </Row>
{/if}
<div class="reset"><Button small onclick={()=>onchange(defaults)}>{t.resetAll}</Button></div>
<CaptionModels/>

<style>
  .anchors {display:grid;grid-template-columns:repeat(3,28px);gap:3px;}
  button {background:var(--surface);color:var(--text);border:1px solid var(--border-strong);border-radius:var(--r-control);height:20px;}
  button:hover {background:var(--surface-hover);}
  button[aria-pressed=true] {background:var(--accent-dim);border-color:var(--pick-edge);color:var(--text);}
  button[aria-pressed=true]::after {content:'';display:block;background:currentColor;width:6px;height:6px;border-radius:50%;margin:auto;}
  .reset {margin:10px 0;}
  @media (forced-colors:active) {
    button[aria-pressed=true] {background:Highlight;color:HighlightText;forced-color-adjust:none;}
  }
</style>
