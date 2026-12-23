<script lang="ts">
  import { tick } from 'svelte';
  import Icon from '../../components/Icon.svelte';
  import Segmented from '../../components/Segmented.svelte';
  import Tag from '../../components/Tag.svelte';
  import Toggle from '../../components/Toggle.svelte';
  import { t, status, language } from './captionText';
  import type { CaptionsUI } from './captions.svelte';
  import { options } from './menuModel';
  import CaptionDownload from './CaptionDownload.svelte';
  import CaptionMenuLook from './CaptionMenuLook.svelte';
  import CaptionMenuMore from './CaptionMenuMore.svelte';
  import CaptionMenuLanguage from './CaptionMenuLanguage.svelte';

  let {cc, settings, recent=$bindable([])}: {cc:CaptionsUI;settings:()=>void;recent:string[]}=$props();
  let view=$state<'root'|'spoken'|'more'>('root');
  let body: HTMLDivElement;
  const offered=$derived(options(cc.caps));
  async function page(next: typeof view) {
    const prior=view;
    view=next;
    await tick();
    body.scrollTop=0;
    body.querySelector<HTMLElement>(next==='root'?'[data-go="'+prior+'"]':'button')?.focus();
  }
  function pick(spoken:string) {
    if(spoken!=='auto')recent=[spoken,...recent.filter(tag=>tag!==spoken)].slice(0,3);
    cc.change({spoken});
    void page('root');
  }
</script>

<div class="quick" data-caption bind:this={body}>
  {#if view==='root'}
    <div class="line">
      <strong class="title">{t.title}<Tag label={t.beta} hint={t.betaHint}/></strong>
      {#if !cc.needs}<Toggle label={t.title} checked={cc.enabled} disabled={offered.disabled} onchange={cc.toggle}/>{/if}
    </div>
    {#if !cc.needs}
      <div class="label" role="status">{import.meta.env.DEV ? t.demo+' · ' : ''}{offered.disabled?t.disabled:status(cc.status)}</div>
    {/if}
    {#if cc.enabled && !import.meta.env.DEV}<CaptionDownload {cc}/>{/if}
    <hr/>
    {#if offered.translate}
      <div class="line">{t.show}
        <Segmented label={t.show} options={(['original','en'] as const).map(value=>({value,label:t[value]}))}
          value={cc.look.show} onchange={show=>cc.change({show})}/>
      </div>
    {/if}
    {#if offered.language}
      <button class="line" data-go="spoken" onclick={()=>page('spoken')}>
        {t.spoken}<span>{language(cc.look.spoken)} <Icon name="chevronRight" size={14}/></span>
      </button>
    {/if}
    <CaptionMenuLook {cc}/>
    <hr/>
    <button class="line" data-go="more" onclick={()=>page('more')}>{t.more}<Icon name="chevronRight" size={14}/></button>
    <button class="line" onclick={()=>{cc.open=false;settings();}}>{t.settings}<Icon name="settings" size={14}/></button>
  {:else}
    <button class="back" onclick={()=>page('root')}><Icon name="chevronLeft" size={14}/>{t.back}</button>
    <strong>{t[view]}</strong>
    {#if view==='spoken'}<CaptionMenuLanguage {cc} {recent} {pick}/>
    {:else}<CaptionMenuMore {cc}/>{/if}
  {/if}
</div>

<style>
  .quick {width:min(284px,100vw - 30px);max-height:calc(100vh - 30px);overflow:auto;overscroll-behavior:contain;
    padding:6px;display:grid;gap:5px;color:var(--text);font:var(--text-base)/1.4 var(--font-ui);background:var(--elevated);}
  .quick :global(.line),.quick :global(.buttons),.back,.line span {display:flex;align-items:center;gap:4px;}
  .title {display:flex;align-items:center;gap:7px;}
  .quick :global(.line) {justify-content:space-between;min-height:28px;padding:0 5px;flex-wrap:wrap;}
  .quick :global(.label) {color:var(--muted);padding:0 5px;font-size:var(--text-sub);text-transform:none;letter-spacing:normal;font-weight:400;}
  /* Full-width pickers end where the rows' text does. */
  .quick > :global(.seg.fill) {width:auto;margin:0 5px;}
  .quick > strong {padding:0 5px;}
  /* The menu's own rows; Segmented, Toggle and Button bring their style with them. */
  .quick :global(button:where(:not(.seg *,.toggle,.btn))) {border:0;background:transparent;color:var(--text);font:inherit;text-align:start;
    border-radius:var(--r-control);padding:5px 7px;min-height:28px;transition:background var(--fast);}
  .quick :global(.buttons button) {flex:1;text-align:center;background:var(--surface);box-shadow:inset 0 0 0 1px var(--border);}
  .quick :global(button:where(:not(.seg *,.toggle,.btn)):hover) {background:var(--surface-hover);}
  .quick :global(button[aria-pressed=true]) {color:var(--accent-text);background:var(--accent-dim);}
  .quick :global(:focus-visible) {outline:2px solid var(--focus-ring);outline-offset:-2px;}
  .quick :global(hr) {border:0;border-top:1px solid var(--border);margin:2px 0;}
  @media(prefers-reduced-motion:reduce){.quick :global(button){transition:none;}}
  @media(forced-colors:active){.quick :global([aria-pressed=true]){outline:1px solid Highlight;outline-offset:-1px;}}
</style>
