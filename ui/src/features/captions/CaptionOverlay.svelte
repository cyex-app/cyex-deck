<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { layer } from '../../lib/escape';
  import { containRect } from '../player/videoRect';
  import { layout, reposition, resize, safeRect, snap, clamp, rest, lift, pullsUp, type Grip } from './geometry';
  import { wrap } from './wrap';
  import { rolled, rows, type Row } from './steady';
  import { gesture } from './drag';
  import { step } from './keys';
  import { adapt, brightness, colors } from './contrast';
  import { sample, eligible, region } from './sampler';
  import { t } from './captionText';
  import { tooltip } from '../../components/tooltip.svelte';
  import { stroke, type Look } from './look';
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
  let hostHeight = $state(0);
  let visible = $state(false), paused = $state(true), fontRevision = $state(0);
  let alpha = $state(1), draft = $state.raw<Look>();
  /** V118-37 Where the dragged box has snapped: 0, .5 or 1 of the area. */
  let guide = $state.raw<{ x?: number; y?: number }>({});
  const drag = gesture();
  let start: Look | undefined, captured = $state<number>();
  /** The draft is drawn at its own place, not lifted over the controls. */
  let free = $state(false);
  const current = $derived(draft ?? look);
  const box = $derived(layout(safe,picture.height,current));
  // V118-39 Only the big player: the small one has its own bar, the settings preview none.
  const up = $derived(video && !mini ? lift(box,hostHeight) : 0);
  const palette = $derived(colors(current,light === undefined ? alpha : adapt(0,light)));
  const family = $derived(current.font === 'app' ? 'IBM Plex Sans' : current.font);
  /** V118-48 The last text stays while the box is moved: it must not go away under the pointer. */
  let kept = '';
  $effect.pre(() => { if (text) kept = text; });
  const cue = $derived(text || (adjusting ? t.preview : draft || captured !== undefined ? kept : ''));
  let context: CanvasRenderingContext2D | null;
  const lines = $derived.by(() => {
    if (!box.visible || !cue) return [];
    void fontRevision;
    context ??= document.createElement('canvas').getContext('2d');
    if (context) context.font = current.weight + ' ' + box.font + 'px "' + family + '", sans-serif';
    return wrap(cue,Math.floor(box.width)-18-border*2,box.lines,s=>context?.measureText(s).width ?? s.length*box.font);
  });
  const border = $derived(stroke(current.outline,box.font));
  // V118-36 A line that moves up slides there, so the eye can follow it.
  let before: string[] = [];
  let shown = $state.raw<Row[]>([]);
  $effect.pre(() => {
    const now = lines;
    untrack(()=>{ shown = rows(shown,now); });
  });
  $effect(() => {
    const now = lines, up = rolled(before,now);
    before = now;
    if (!up || !button || adjusting || matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    const from = untrack(()=>box.lineHeight)*up;
    for (const line of button.querySelectorAll(':scope > span:not(.handles)'))
      line.animate([{transform:`translateY(${from}px)`},{transform:'none'}],{duration:180,easing:'cubic-bezier(.2,0,0,1)'});
  });

  function finish(commit: boolean) {
    drag.end();
    start = undefined;
    guide = {};
    free = false;
    if (captured !== undefined && button?.hasPointerCapture(captured)) button.releasePointerCapture(captured);
    captured = undefined;
    if (commit && draft) {
      const { place, width, size } = draft;
      onchange({ ...(place !== look.place ? {place} : {}), ...(width !== look.width ? {width} : {}), ...(size !== look.size ? {size} : {}) });
    }
    draft = undefined;
    if (adjusting) { close(); button?.blur(); }
  }
  /** As it is seen: over the controls it stands higher than its place. */
  function raised(): Look {
    const over = up && !free && button?.closest('.shell.show, .shell:has([data-bar] :focus-visible)');
    return over ? {...current,place:reposition(safe,box,0,-up,current.place)} : current;
  }
  function down(e: PointerEvent) {
    if (start || e.button || !e.isPrimary || !button) return;
    e.stopPropagation();
    button.focus({preventScroll:true});
    button.setPointerCapture(e.pointerId);
    captured = e.pointerId;
    const mode = (e.target as HTMLElement).dataset.grip as Grip || 'move';
    start = pullsUp(mode) ? raised() : current;
    drag.begin(e.pointerId,mode,e.clientX,e.clientY);
  }
  function move(e: PointerEvent) {
    const delta = drag.delta(e.pointerId,e.clientX,e.clientY);
    if (!delta || !start) return;
    const { mode, dx, dy } = delta;
    let value: Partial<Look>;
    if (mode === 'move') {
      const from = layout(safe,picture.height,start), free = reposition(safe,from,dx,dy,start.place);
      const to = e.ctrlKey || e.altKey ? { place: free } : snap(safe,from,free);
      guide = to;
      value = { place: to.place };
    } else value = resize(safe,picture.height,start,mode,dx,dy);
    if (pullsUp(mode)) free = true;
    draft = {...start,...value};
  }
  $effect(() => {
    if (!button) return;
    const cancel = () => { if (start) finish(false); };
    window.addEventListener('blur',cancel);
    // Without its button no pointer event ends the press.
    return () => { window.removeEventListener('blur',cancel); cancel(); };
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
    // V118-49 Up or down starts from where it is seen, else the first steps only use up the lift.
    const from = dy ? raised() : current;
    if (dy) free = true;
    draft={...from,place:reposition(safe,layout(safe,picture.height,from),dx,dy,from.place),size:clamp(from.size+size,.5,3)};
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
    let frame=0, active=true, seen=false;
    function measure() {
      frame=0;
      const w=host.clientWidth, h=host.clientHeight;
      visible=!!w && !!h && !document.hidden;
      paused=v?.paused ?? true;
      if (!visible && start) finish(false);
      // V118-105 Moving it ends when its tab goes out of sight: its layer held every shortcut back.
      if (seen && (!w || !h) && adjusting) finish(false);
      seen=!!w && !!h;
      if (!w || !h) return;
      const p=containRect(w,h,v?.videoWidth ?? w,v?.videoHeight ?? h);
      const inset=v ? (compact ? 40 : Math.min(38,h*.1)) : 6;
      const bottom=v ? (compact ? 42 : rest(h)) : 6;
      const a=safeRect(p,Math.max(4,inset-p.top),Math.max(4,bottom-(h-p.top-p.height)));
      if (start && (picture.width!==p.width || picture.height!==p.height)) finish(false);
      picture=p;safe=a;hostHeight=h;fontRevision++;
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

<div class="bounds" class:mini bind:this={host}>
  {#if visible && guide.x !== undefined}
    <span class="guide" aria-hidden="true" style:left={safe.left+safe.width*guide.x+'px'} style:top={safe.top+'px'} style:height={safe.height+'px'}></span>
  {/if}
  {#if visible && guide.y !== undefined}
    <span class="guide flat" aria-hidden="true" style:top={safe.top+safe.height*guide.y+'px'} style:left={safe.left+'px'} style:width={safe.width+'px'}></span>
  {/if}
  {#if visible && lines.length}
    <button type="button" class="cue" data-caption bind:this={button}
      class:editing={adjusting || !!draft} class:held={free && !!draft} style:--lift={up+'px'} use:tooltip={t.help}
      style:left={box.left+'px'} style:top={box.top+'px'} style:width={box.width+'px'} style:height={box.height+'px'}
      style:font-family={'"'+family+'", sans-serif'} style:font-size={box.font+'px'} style:font-weight={current.weight}
      style:line-height={box.lineHeight+'px'} style:text-align={current.align} style:color={palette.color}
      style:background={'color-mix(in srgb, '+palette.back+' '+palette.backOpacity*100+'%, transparent)'}
      style:--stroke={border+'px'} onpointerdown={down} onpointermove={move} onpointerup={end}
      onlostpointercapture={end} onpointercancel={end} onkeydown={key} oncontextmenu={(e)=>e.preventDefault()}
      onblur={()=>{if (!adjusting && !start && draft) finish(true);}}>
      {#each shown as row (row.id)}<span dir="auto">{#each row.words as w, i}{i ? ' ' : ''}<i class:still={adjusting} style:animation-delay={w.wait+'s'}>{w.text}</i>{/each}</span>{/each}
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
  /* V118-78 Over the small player's play button, which lies on the whole picture. */
  .bounds.mini {z-index:3;}
  /* V118-39 Low while the controls are hidden, above them while they show. */
  .cue {transition:translate var(--base) var(--ease);}
  :global(.shell.show) .cue:not(.held),:global(.shell:has([data-bar] :focus-visible)) .cue:not(.held) {translate:0 calc(-1 * var(--lift));}
  .cue.held {transition:none;}
  @media (prefers-reduced-motion:reduce) {.cue {transition:none;}}
  /* The line being spoken is always the lowest one. */
  .cue {position:absolute;box-sizing:border-box;display:flex;flex-direction:column;justify-content:flex-end;align-items:stretch;overflow:hidden;border:none;padding:4px 8px;
    border-radius:var(--r-control);pointer-events:auto;touch-action:none;cursor:move;user-select:none;}
  .cue > span:not(.handles) {display:block;white-space:pre;overflow:hidden;text-overflow:ellipsis;letter-spacing:normal;word-spacing:normal;padding:0 calc(var(--stroke) / 2);-webkit-text-stroke:var(--stroke) black;paint-order:stroke fill;}
  .cue i {font-style:inherit;animation:word 200ms ease-out backwards;}
  .cue i.still {animation:none;}
  @keyframes word {from {opacity:0;}}
  @media (prefers-reduced-motion:reduce) {.cue i {animation:none;}}
  .handles {visibility:hidden;}
  .cue:hover .handles,.cue:focus-visible .handles,.editing .handles {visibility:visible;}
  .guide {position:absolute;width:1px;background:#fff;opacity:.8;box-shadow:0 0 0 1px rgba(0,0,0,.45);translate:-.5px 0;}
  .guide.flat {width:auto;height:1px;translate:0 -.5px;}
  .actions {position:absolute;top:4px;left:50%;transform:translateX(-50%);display:flex;gap:4px;pointer-events:auto;}
  .actions.compact {left:4px;transform:none;}
  .actions.lower {top:auto;bottom:4px;}
  .actions button {color:var(--text);background:var(--surface);border:1px solid var(--border);border-radius:var(--r-control);padding:3px 8px;}
  .actions button:focus-visible {outline:2px solid var(--focus-ring);outline-offset:-2px;}
  /* White with a dark edge, like the handles and guides: seen on any picture in every theme. */
  .cue:focus-visible,.editing {outline:2px solid #fff;outline-offset:-2px;box-shadow:0 0 0 1px rgba(0,0,0,.6),inset 0 0 0 3px rgba(0,0,0,.6);}
  @media (forced-colors:active) {
    .cue {background:Canvas!important;color:CanvasText!important;box-shadow:none;}
    .cue:focus-visible,.editing {outline-color:Highlight;}
    .cue > span:not(.handles) {-webkit-text-stroke:0;}
  }
</style>
