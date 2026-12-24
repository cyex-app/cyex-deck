import type { CaptionEvent, CaptionFeed, CaptionRequest, CaptionStatus } from './contract.ts';
import { defaults, draft, resolveLook, type Look } from './look.ts';
import { options } from './menuModel.ts';
import { LONG_REST, REST, rewritten, STANDS, steady } from './steady.ts';

/** Seconds an unfinished on-device line stays without news. */
const QUIET = 4;
/** Seconds a finished one stays: about 15 characters a second, 2 to 6 s. */
const reading = (text: string) => Math.min(6, Math.max(2, text.length / 15));

interface Line { event: CaptionEvent; until: number; text: string; at: number; changed: number; anew: boolean; grow: ReturnType<typeof steady> }

export function session(feed: CaptionFeed, tile: string, now: () => number,
    show: (value: string) => void, status: (s: CaptionStatus) => void, paused: () => boolean = () => false) {
  let current: Line | undefined, unsubscribe: (() => void) | undefined;
  /** The finished line before the current one. V118-36 On-device it stays as long as the current
   *  one: going on its own would pull the line being spoken up. */
  let above: Line | undefined;
  let newest: CaptionEvent | undefined;
  let key = '', token = 0;
  // Stream captions carry their own times. On-device ones arrive after the words they stand for,
  // so they count from their arrival.
  const until = (e: CaptionEvent) => e.source === 'native'
    ? e.end + (e.kind === 'final' ? 1.5 : 0)
    : Math.max(now(), e.end) + (e.kind === 'final' ? reading(e.text) : QUIET);
  const text = (l: Line | undefined, t: number) => (l && t >= l.event.start && t <= l.until ? l.text : '');
  function tick() {
    const t = now(), c = current;
    // V118-46 Paused, the time to rest never comes: someone is reading.
    if (c?.event.kind === 'partial' && c.event.source !== 'native' && (paused() || t - c.at >= (c.anew ? LONG_REST : REST) || (c.anew && t - c.changed >= STANDS))) {
      const all = c.grow.rest();
      if (all !== c.text) { c.text = all; c.changed = t; }
    }
    show([text(above, t), text(current, t)].filter(Boolean).join('\n'));
  }
  function clear() { current = above = undefined; show(''); }
  function sync(request: CaptionRequest | null) {
    const next = request ? JSON.stringify([request.source, request.spoken, request.show]) : '';
    if (key === next) return;
    key = next;
    const mine = ++token;
    unsubscribe?.();
    unsubscribe = undefined;
    newest = undefined;
    clear();
    status(request ? {state:'starting'} : {state:'off'});
    if (!request) return;
    unsubscribe = feed.open(tile, request, {
      status(s) {
        if (mine !== token) return;
        if (s.state !== 'listening') clear();
        status(s);
      },
      event(e) {
        if (mine !== token || e.tile !== tile) return;
        const c = newest;
        if (c && (e.generation < c.generation || (e.generation === c.generation &&
          (e.cue < c.cue || (e.cue === c.cue && e.revision <= c.revision))))) return;
        newest = e;
        const was = current;
        if (was && (e.source === 'native' || e.generation !== was.event.generation)) above = undefined;
        else if (was && e.cue !== was.event.cue) above = was.event.kind === 'final' && was.event.text && was.until >= now() ? was : undefined;
        const same = was && was.event.cue === e.cue && was.event.generation === e.generation ? was : undefined;
        const grow = same?.grow ?? steady(), anew = rewritten(e);
        const plain = e.source === 'native' || e.kind === 'final';
        const text = plain ? e.text : grow.next(e.text, anew);
        current = { event: e, until: until(e), at: now(), changed: same && same.text === text ? same.changed : now(), anew, grow, text };
        if (above) above.until = current.until = Math.max(above.until, current.until);
        tick();
      },
    });
  }
  return { sync, tick };
}

type TilePrefs = { id: string; captions?: boolean; captionLook?: Partial<Look> | null };
type Local = { enabled:boolean; look:Partial<Look> | null };
export function captions(tile: () => TilePrefs, global: () => Look, media: () => HTMLVideoElement | undefined,
    source: CaptionFeed, save: (tile:string, enabled:boolean, look: Partial<Look> | null) => Promise<unknown>,
    patch: (look: Partial<Look>) => void) {
  let editing = $state(false), menu = $state(false);
  /** CC was just pressed: the menu opens by itself if there is something to download first. */
  let asked = $state(false);
  let text = $state(''), status = $state<CaptionStatus>({ state:'off' });
  let pending = $state.raw<Local>(), preview = $state.raw<Partial<Look>>();
  const id = $derived(tile().id);
  const caps = $derived(source.capabilities(id));
  const available = $derived(!options(caps).disabled);
  const local = $derived(pending ?? {enabled:!!tile().captions,look:tile().captionLook ?? null});
  const enabled = $derived(available && local.enabled);
  const look = $derived(resolveLook(global() ?? defaults,preview ?? local.look));
  /** Pass 7: on, but its model isn't downloaded. */
  const needs = $derived(enabled && status.state === 'unavailable' && status.reason === 'needsDownload');
  let timer: ReturnType<typeof setTimeout> | undefined;
  let serial = Promise.resolve();
  function write(value: Local) {
    const target = id;
    pending = value;
    const send = () => save(target,value.enabled,value.look).then(()=>{});
    serial = serial.then(send,send).finally(()=>{ if (pending === value) pending = undefined; });
  }
  const run = draft<Partial<Look>>(value => {
    preview = undefined;
    write({enabled:local.enabled,look:Object.keys(value).length ? value : null});
  });
  function finish() { clearTimeout(timer); run.finish(); }
  function change(changes: Partial<Look>, repeat: boolean | 'drag' = false) {
    const next = { ...(preview ?? local.look), ...changes };
    preview = next;
    run.set(next);
    clearTimeout(timer);
    if (repeat === 'drag') return;
    if (repeat) timer = setTimeout(finish,300);
    else finish();
  }
  function inherit(...keys: (keyof Look)[]) {
    const next = { ...(preview ?? local.look) };
    for (const key of keys) delete next[key];
    run.set(next);
    finish();
  }
  $effect(() => {
    if (!asked || !enabled || status.state === 'off' || status.state === 'starting') return;
    asked = false;
    if (needs) menu = true;
  });
  $effect(() => {
    const target = id, v = media();
    if (!v) return;
    const player = session(source,target,()=>v.currentTime,s=>text=s,s=>status=s,()=>v.paused);
    $effect(() => {
      const {source,spoken,show} = look;
      player.sync(enabled ? {source,spoken,show} : null);
    });
    $effect(() => {
      if (!enabled) return;
      const events = ['timeupdate','pause'];
      for (const e of events) v.addEventListener(e,player.tick);
      return () => { for (const e of events) v.removeEventListener(e,player.tick); };
    });
    return () => {
      player.sync(null);
      clearTimeout(timer); run.cancel(); preview=undefined;
      pending=undefined; editing=false; menu=false; asked=false;
    };
  });
  const toggle = () => { if (available) { finish(); editing=false; write({...local,enabled:!enabled}); } };
  return {
    get tile(){return id;}, get needs(){return needs;},
    get text(){return text;}, get status(){return status;}, get caps(){return caps;},
    get enabled(){return enabled;}, get look(){return look;},
    get adjusting(){return editing;}, set adjusting(v:boolean){editing=v;},
    get open(){return menu;}, set open(v:boolean){menu=v; if(!v)finish();},
    toggle,
    /** The CC button: on and off, or the menu while there is something to download. */
    press(){ if (needs) menu = !menu; else { asked = !enabled; toggle(); } },
    change, inherit, finish,
    restore(){ const {source,spoken,show} = preview ?? local.look ?? {};
      run.set({...(source && {source}),...(spoken && {spoken}),...(show && {show})});finish(); },
    makeDefault(){
      const {source:_,spoken:__,show:___,...appearance}=look;
      patch(appearance);
    },
  };
}
export type CaptionsUI = ReturnType<typeof captions>;
