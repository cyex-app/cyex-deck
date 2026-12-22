<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { layer } from '../../lib/escape';
  import { containRect } from '../player/videoRect';
  import { layout, reposition, resize, safeRect, clamp, type Grip } from './geometry';
  import { wrap } from './wrap';
  import { gesture } from './drag';
  import { step } from './keys';
  import { adapt, brightness, colors } from './contrast';
  import { sample, eligible, region } from './sampler';
  import { t } from './captionText';
  import { tooltip } from '../../components/tooltip.svelte';
  import type { Look } from './look';
  import CaptionHandles from './CaptionHandles.svelte';

  interface Props {
    video?: HTMLVideoElement;
    look: Look;
    text: string;
    adjusting?: boolean;
    onchange: (change: Partial<Look>) => void;
    close: () => void;
    light?: number;
    mini?: boolean;
  }
  let { video, look, text, adjusting=false, onchange, close, light, mini=false }: Props = $props();
  let host: HTMLDivElement;
  let button = $state<HTMLButtonElement>();
  let picture = $state(containRect(0,0,0,0));
  let safe = $state(containRect(0,0,0,0));
  let visible = $state(false), paused = $state(true), fontRevision = $state(0);
  let alpha = $state(1), draft = $state.raw<Look>();
  const drag = gesture();
  let start: Look | undefined, captured: number | undefined;
  const current = $derived(draft ?? look);
  const box = $derived(layout(safe,picture.height,current));
  const palette = $derived(colors(current,light === undefined ? alpha : adapt(0,light)));
  const family = $derived(current.font === 'app' ? 'IBM Plex Sans' : current.font);
  const cue = $derived(text || (adjusting ? t.preview : ''));
  let context: CanvasRenderingContext2D | null;
  const lines = $derived.by(() => {
    if (!box.visible || !cue) return [];
    void fontRevision;
    context ??= document.createElement('canvas').getContext('2d');
    if (context) context.font = current.weight + ' ' + box.font + 'px "' + family + '", sans-serif';
    return wrap(cue,Math.floor(box.width)-18-border*2,box.lines,s=>context?.measureText(s).width ?? s.length*box.font);
  });
  const border = $derived(current.outline === 'none' ? 0 : current.outline === 'thin' ? 1 : 2);

  function finish(commit: boolean) {
    drag.end();
    start = undefined;
    if (captured !== undefined && button?.hasPointerCapture(captured)) button.releasePointerCapture(captured);
    captured = undefined;
    if (commit && draft) {
      const { place, width, size } = draft;
      onchange({ ...(place !== look.place ? {place} : {}), ...(width !== look.width ? {width} : {}), ...(size !== look.size ? {size} : {}) });
    }
    draft = undefined;
    if (adjusting) { close(); button?.blur(); }
  }
  function down(e: PointerEvent) {
    if (start || e.button || !e.isPrimary || !button) return;
    e.stopPropagation();
    button.focus({preventScroll:true});
    button.setPointerCapture(e.pointerId);
    captured = e.pointerId;
    start = current;
    drag.begin(e.pointerId,(e.target as HTMLElement).dataset.grip as Grip || 'move',e.clientX,e.clientY);
  }
  function move(e: PointerEvent) {
    const delta = drag.delta(e.pointerId,e.clientX,e.clientY);
    if (!delta || !start) return;
    const { mode, dx, dy } = delta;
    const value = mode === 'move'
      ? {place:reposition(safe,layout(safe,picture.height,start),dx,dy,start.place)}
      : resize(safe,picture.height,start,mode,dx,dy);
    draft = {...start,...value};
  }
  $effect(() => {
    if (!button) return;
    const cancel = () => { if (start) finish(false); };
    window.addEventListener('blur',cancel);
    return () => window.removeEventListener('blur',cancel);
  });
  function end(e: PointerEvent) {
    if (drag.end(e.pointerId)) finish(e.type==='pointerup');
  }
  function key(e: KeyboardEvent) {
    const delta = step(e.key,e.shiftKey);
    if (!delta && e.key!=='Enter' && e.key!=='Escape') return;
    e.preventDefault(); e.stopPropagation();
    if (!delta) {finish(e.key==='Enter');return;}
    const {dx,dy,size}=delta;
    draft={...current,place:reposition(safe,box,dx,dy,current.place),size:clamp(current.size+size,.5,3)};
  }
  $effect(() => {
    if (!adjusting && !draft) return;
    return layer('menu',()=>finish(false));
  });
  $effect(() => {
    if (adjusting && button) button.focus({preventScroll:true});
  });
  $effect(() => {
    const v=video, compact=mini;
    let frame=0, active=true;
    function measure() {
      frame=0;
      const w=host.clientWidth, h=host.clientHeight;
      visible=!!w && !!h && !document.hidden;
      paused=v?.paused ?? true;
      if (!visible && start) finish(false);
      if (!w || !h) return;
      const p=containRect(w,h,v?.videoWidth ?? w,v?.videoHeight ?? h);
      const inset=v ? (compact ? 40 : Math.min(38,h*.1)) : 6;
      const bottom=v ? (compact ? 42 : Math.min(88,h*.54)) : 6;
      const a=safeRect(p,Math.max(4,inset-p.top),Math.max(4,bottom-(h-p.top-p.height)));
      if (start && (picture.width!==p.width || picture.height!==p.height)) finish(false);
      picture=p;safe=a;fontRevision++;
    }
    function schedule() { if(active && !frame) frame=requestAnimationFrame(measure); }
    const ro=new ResizeObserver(schedule);
    ro.observe(host);
    const events=['resize','loadedmetadata','pause','playing','ended'];
    for(const event of events) v?.addEventListener(event,schedule);
    document.addEventListener('visibilitychange',schedule);
    document.fonts.addEventListener('loadingdone',schedule);
    document.fonts.addEventListener('loadingerror',schedule);
    void document.fonts.ready.then(schedule);
    window.addEventListener('resize',schedule);
    if (v) document.addEventListener('fullscreenchange',schedule);
    let density: MediaQueryList;
    function watchDensity() {
      density=matchMedia('(resolution: '+window.devicePixelRatio+'dppx)');
      density.addEventListener('change',changed,{once:true});
    }
    function changed() { watchDensity(); schedule(); }
    watchDensity();
    untrack(measure);
    void tick().then(schedule);
    return ()=>{
      density.removeEventListener('change',changed);
      active=false;
      ro.disconnect(); cancelAnimationFrame(frame);
      for(const event of events) v?.removeEventListener(event,schedule);
      document.removeEventListener('visibilitychange',schedule);
      document.fonts.removeEventListener('loadingdone',schedule);
      document.fonts.removeEventListener('loadingerror',schedule);
      window.removeEventListener('resize',schedule);
      document.removeEventListener('fullscreenchange',schedule);
    };
  });
  const sampling = $derived(eligible({enabled:look.contrast==='adaptive',text:!!text,visible:visible && box.visible,paused}));
  $effect(() => {
    const v=video;
    alpha=1;
    if (!v || !sampling) return;
    const canvas=document.createElement('canvas');
    canvas.width=12;canvas.height=4;
    const ctx=canvas.getContext('2d',{willReadFrequently:true});
    if (!ctx) return;
    return untrack(()=>sample(()=>{
      if(!v.videoWidth || v.readyState<2) return 1;
      ctx.drawImage(v,...region(picture,box,v.videoWidth,v.videoHeight),0,0,12,4);
      return brightness(ctx.getImageData(0,0,12,4).data);
    },value=>alpha=value,(fn,delay)=>{
      const handle=setTimeout(fn,delay);
      return ()=>clearTimeout(handle);
    }));
  });
</script>

<div class="bounds" bind:this={host}>
  {#if visible && lines.length}
    <button type="button" class="cue" data-caption bind:this={button}
      class:editing={adjusting || !!draft} use:tooltip={t.help}
      style:left={box.left+'px'} style:top={box.top+'px'} style:width={box.width+'px'} style:height={box.height+'px'}
      style:font-family={'"'+family+'", sans-serif'} style:font-size={box.font+'px'} style:font-weight={current.weight}
      style:line-height={box.lineHeight+'px'} style:text-align={current.align} style:color={palette.color}
      style:background={'color-mix(in srgb, '+palette.back+' '+palette.backOpacity*100+'%, transparent)'}
      style:--stroke={border+'px'} onpointerdown={down} onpointermove={move} onpointerup={end}
      onlostpointercapture={end} onpointercancel={end} onkeydown={key} oncontextmenu={(e)=>e.preventDefault()}
      onblur={()=>{if (!adjusting && !start && draft) finish(true);}}>
      {#each lines as line}<span dir="auto">{line}</span>{/each}
      <span class="handles"><CaptionHandles /></span>
    </button>
    {#if adjusting}
      <div class="actions" class:compact={video && (mini || box.top<34)} class:lower={!video && box.top<34} data-caption>
        <button onclick={()=>finish(false)}>{t.cancel}</button>
        <button onclick={()=>finish(true)}>{t.done}</button>
      </div>
    {/if}
  {/if}
</div>

<style>
  .bounds {position:absolute;inset:0;overflow:hidden;pointer-events:none;}
  .cue {position:absolute;box-sizing:border-box;overflow:hidden;border:none;padding:4px 8px;
    border-radius:var(--r-control);pointer-events:auto;touch-action:none;cursor:move;user-select:none;}
  .cue > span:not(.handles) {display:block;white-space:pre;overflow:hidden;text-overflow:ellipsis;letter-spacing:normal;word-spacing:normal;-webkit-text-stroke:var(--stroke) var(--scrim-strong);paint-order:stroke fill;}
  .handles {visibility:hidden;}
  .cue:hover .handles,.cue:focus-visible .handles,.editing .handles {visibility:visible;}
  .actions {position:absolute;top:4px;left:50%;transform:translateX(-50%);display:flex;gap:4px;pointer-events:auto;}
  .actions.compact {left:4px;transform:none;}
  .actions.lower {top:auto;bottom:4px;}
  .actions button {color:var(--text);background:var(--surface);border:1px solid var(--border);border-radius:var(--r-control);padding:3px 8px;}
  button:focus-visible,.editing {outline:2px solid var(--focus-ring);outline-offset:-2px;}
  @media (forced-colors:active) {
    .cue {background:Canvas!important;color:CanvasText!important;box-shadow:none;}
    .cue > span:not(.handles) {-webkit-text-stroke:0;}
  }
</style>
