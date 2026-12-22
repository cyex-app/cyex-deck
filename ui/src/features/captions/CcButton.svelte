<script module lang="ts">
  let dismiss: (()=>void) | undefined;
</script>

<script lang="ts">
  import { untrack } from 'svelte';
  import Icon from '../../components/Icon.svelte';
  import Popover from '../../components/Popover.svelte';
  import { tooltip } from '../../components/tooltip.svelte';
  import type { CaptionsUI } from './captions.svelte';
  import CaptionMenu from './CaptionMenu.svelte';
  import { t } from './captionText';
  import { options } from './menuModel';

  let {cc, settings}: {cc:CaptionsUI;settings:()=>void}=$props();
  let anchor=$state<HTMLDivElement>(), trigger: HTMLButtonElement;
  let recent=$state<string[]>([]);
  const disabled=$derived(options(cc.caps).disabled);

  function open(e:MouseEvent) {
    e.preventDefault();
    e.stopPropagation();
    if (!disabled) {trigger.focus({preventScroll:true});cc.open=true;}
  }
  $effect(()=>{
    if (!cc.open) return;
    untrack(()=>dismiss?.());
    const close=()=>{cc.open=false;};
    dismiss=close;
    // Consume the dismissing press before Shell maps it to playback.
    function outside(e:MouseEvent) {
      const target=e.target as HTMLElement;
      if(e.button !== 0 || anchor?.contains(target) || !target.closest('.shell') || target.closest('button, input, a, [data-caption]')) return;
      cc.open=false;
      e.preventDefault();
      e.stopPropagation();
    }
    window.addEventListener('pointerdown',outside,true);
    return ()=>{
      if (dismiss===close) dismiss=undefined;
      window.removeEventListener('pointerdown',outside,true);
    };
  });
</script>

<div class="split" data-caption bind:this={anchor}>
  <button aria-label={disabled?t.disabled:t.title} aria-pressed={cc.enabled} aria-disabled={disabled}
    use:tooltip={disabled?t.disabled:t.title} onclick={cc.toggle} oncontextmenu={open}>{t.cc}</button>
  <button aria-label={disabled?t.disabled:t.open} aria-haspopup="dialog" aria-expanded={cc.open} aria-disabled={disabled}
    use:tooltip={disabled?t.disabled:t.open} bind:this={trigger} oncontextmenu={open}
    onclick={()=>{if(!disabled)cc.open=!cc.open;}}>
    <Icon name="chevronDown" size={14}/>
  </button>
  <Popover portalAnchor={anchor} bind:open={cc.open} label={t.title} side="above">
    <CaptionMenu {cc} {settings} bind:recent/>
  </Popover>
</div>

<style>
  .split {flex:none;display:flex;align-items:center;height:32px;}
  .split > button {display:grid;place-content:center;width:28px;height:28px;background:transparent;
    border:none;border-radius:var(--r-control);padding:0;color:var(--on-video);font:600 var(--text-base) var(--font-ui);}
  .split > button + button {width:18px;}
  .split > button:hover {background:var(--on-video-faint);}
  .split > button[aria-pressed=true] {text-decoration:underline 2px;text-underline-offset:4px;background:var(--scrim-strong);}
  .split > button[aria-disabled=true] {color:var(--on-video-dim);}
  .split > button:focus-visible {outline:2px solid var(--focus-ring);outline-offset:2px;}
  @container bar (max-width:240px) {
    .split > button {width:23px;}
    .split > button + button {width:16px;}
  }
</style>
