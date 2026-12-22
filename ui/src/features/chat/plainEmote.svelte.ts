// V114-M50 Plain emotes (plainLook.ts) drawn without a component. Body.svelte puts a static
// `<span class="emote-wrap"><img class="emote"></span>` with `use:` this action; the action fills it
// in, one capture listener on the document notes what loaded pictures tell, and one effect for the
// whole window draws them all again when a setting they show changes (emote size, same height,
// theme, still frames, screen density, a chat's own sizes). Whether one shows as a picture at all
// (service switches, hidden emotes) is Body's choice: the name is ChatEmote's to write.
// ChatEmote cost about 20 KB of state per emote (flood-4b: 4.800 emotes, +98 MB heap).

import { untrack } from 'svelte';
import { imgDecoding } from '../../lib/platform';
import type { Fragment } from '../../ipc/bindings/Fragment';
import type { Layer } from '../../ipc/bindings/Layer';
import type { Provider } from '../../ipc/bindings/Provider';
import { cyextvOn } from '../../lib/cyextv';
import { density } from '../../lib/density.svelte';
import { focus } from '../../lib/focus.svelte';
import { settings } from '../../lib/settings.svelte';
import { smallSeen } from '../emotes/drawSize';
import type { EmoteDraw } from '../emotes/emoteDraw';
import { fetchMoving, isIn, movingIn, onMoving } from '../emotes/firstLoop.svelte';
import { hidden } from '../emotes/hidden.svelte';
import { smileys } from '../emotes/smiley';
import { holdCard } from './cardData';
import { noteSmall, noteSmiley } from './emoteLoad';
import { maskOf, plainLook, type EmoteFragment, type PictureLook, type PlainView, type RunMask, type Seen } from './plainLook';

/** V110-E13 Each service has its own switch; E4 the user hid it. */
export function showsEmote(provider: Provider, id: string): boolean {
  const c = settings.v.chat;
  let on: boolean;
  switch (provider) {
    case 'twitch':
      on = c.twitchEmotes;
      break;
    case 'seventv':
      on = c.seventvEmotes;
      break;
    case 'bttv':
      on = c.bttvEmotes;
      break;
    case 'ffz':
      on = c.ffzEmotes;
      break;
    case 'cyextv':
      on = cyextvOn(c.cyextvEmotes);
      break;
  }
  return on && !hidden.has(provider, id);
}

export type Draw = (() => EmoteDraw) | undefined;

interface Plain {
  f: EmoteFragment;
  draw: Draw;
  img: HTMLImageElement;
  /** The moving picture it waits for, '' when it shows its own. */
  wait: string;
}

const plains = new WeakMap<Element, Plain>();
/** Plain emotes on a page now (mounted; a parked chat's too). */
const live = new Set<HTMLElement>();
/** V114-02 Plain emotes showing their still until this moving picture is in. */
const waiting = new Map<string, Set<HTMLElement>>();
/** The chats' own sizes readers in use, with how many emotes use each. */
const draws = new Map<Draw, number>();
/** Bumped when a chat's sizes come or go, so the effect reads the ones in use and lets go of the rest. */
let drawsAdded = $state(0);
/** What the effect last drew with. */
let drawnKey = '';
let drawnScales = new Map<Draw, number>();

const seen: Seen = { smiley: (id) => smileys.get(id), small: (key) => smallSeen.get(key), loaded: movingIn };
/** ChatEmote's: its pictures follow a moving file coming in (V114-02). */
export const liveSeen: Seen = { ...seen, loaded: isIn };

/** ChatEmote's pictures: what a loaded one tells. */
export function pictureLoaded(img: HTMLImageElement, p: PictureLook, e: Layer, on: Layer | null): void {
  // A line dropped while its picture loaded (scrolled out, chat resumed): its state is gone
  // (Svelte's derived_inert), and the size it would note is for a picture no one sees.
  if (!img.isConnected) return;
  if (p.src !== p.moving) fetchMoving(p.moving);
  if (e.provider === 'twitch') noteSmiley(img, e.id);
  else if (!on) noteSmall(img, e);
}

/** ChatEmote's pictures: a still already in whose moving file is wanted now (the window got focus back)
 *  gets no `load`, so the file is asked for here. */
export function moveWhenIn(img: HTMLImageElement, p: PictureLook) {
  const check = (p: PictureLook) => {
    if (p.src !== p.moving && img.complete && img.naturalWidth) fetchMoving(p.moving);
  };
  check(p);
  return { update: check };
}

/** What a chat's emotes draw with; reactive when read in an effect or a derived. */
export function emoteView(draw: Draw): PlainView {
  const c = settings.v.chat;
  return {
    theme: settings.v.appearance.theme,
    still: focus.still,
    dpr: density.dpr(),
    scale: draw?.().scale ?? c.emoteSize / 100,
    same: c.emoteSameHeight,
  };
}

function setData(el: HTMLElement, name: string, value: string): void {
  if (el.getAttribute(name) !== value) el.setAttribute(name, value);
}

function waitFor(el: HTMLElement, p: Plain, moving: string): void {
  if (p.wait === moving) return;
  if (p.wait) {
    const set = waiting.get(p.wait);
    set?.delete(el);
    if (set?.size === 0) waiting.delete(p.wait);
  }
  p.wait = moving;
  if (!moving) return;
  let set = waiting.get(moving);
  if (!set) waiting.set(moving, (set = new Set()));
  set.add(el);
}

function draw(el: HTMLElement, p: Plain, v: PlainView): void {
  const l = plainLook(p.f, v, seen);
  const img = p.img;
  setData(img, 'src', l.src);
  if (img.className !== l.className) img.className = l.className;
  setData(img, 'style', l.style);
  setData(img, 'alt', l.alt);
  setData(el, 'data-tip', l.tip);
  setData(el, 'data-tip-img', l.tipImg);
  setData(el, 'data-hint', l.hint);
  waitFor(el, p, l.src === l.moving ? '' : l.moving);
  // A still already in that now waits for its moving file (the window got focus back): no `load` comes.
  if (p.wait && img.complete && img.naturalWidth) fetchMoving(p.wait);
}

/** A picture in: start loading its moving file (V114-02), note a smiley or a small one. */
function loaded(e: Event): void {
  const img = e.target as HTMLElement;
  const el = img.parentElement;
  const p = el && plains.get(el);
  // A line dropped while its picture loaded: no one sees what it would note.
  if (!p || p.img !== img || !img.isConnected) return;
  if (p.wait) fetchMoving(p.wait);
  if (p.f.provider === 'twitch') noteSmiley(p.img, p.f.id);
  else noteSmall(p.img, p.f);
}

let watching = false;

/** The listeners, set up with the first plain emote. */
function watch(): void {
  if (watching) return;
  watching = true;
  // `load` doesn't bubble; a capture listener still sees it.
  document.addEventListener('load', loaded, true);
  onMoving((moving) => {
    const set = waiting.get(moving);
    if (!set) return;
    waiting.delete(moving);
    for (const el of set) {
      const p = plains.get(el);
      if (!p) continue;
      p.wait = '';
      draw(el, p, emoteView(p.draw));
    }
  });
}

// The one effect, made here so no component owns it. It reads the settings only while plain emotes are
// on a page: the first one bumps `drawsAdded`.
$effect.root(() => {
  $effect(() => {
    void drawsAdded;
    if (!live.size) return;
    const c = settings.v.chat;
    const base = { theme: settings.v.appearance.theme, still: focus.still, dpr: density.dpr(), same: c.emoteSameHeight };
    const own = c.emoteSize / 100;
    const scales = new Map<Draw, number>();
    for (const d of draws.keys()) scales.set(d, d?.().scale ?? own);
    // A chat coming or going reruns this only to follow its sizes: what was drawn with the same
    // settings stays as it is.
    const key = `${base.theme}|${base.still}|${base.dpr}|${base.same}`;
    const all = key !== drawnKey;
    const was = drawnScales;
    drawnKey = key;
    drawnScales = scales;
    untrack(() => {
      for (const el of live) {
        const p = plains.get(el);
        if (!p) continue;
        const scale = scales.get(p.draw) ?? own;
        if (all || was.get(p.draw) !== scale) draw(el, p, { ...base, scale });
      }
    });
  });
});

function enlist(el: HTMLElement, f: EmoteFragment, own: Draw, v: PlainView): void {
  const p: Plain = { f, draw: own, img: el.firstElementChild as HTMLImageElement, wait: '' };
  plains.set(el, p);
  live.add(el);
  holdCard(el, f);
  const uses = draws.get(own) ?? 0;
  draws.set(own, uses + 1);
  // A new chat's sizes: the effect reads them from now on.
  if (!uses) drawsAdded++;
  watch();
  draw(el, p, v);
}

function release(el: HTMLElement): void {
  const p = plains.get(el);
  if (!p || !live.delete(el)) return;
  waitFor(el, p, '');
  const left = (draws.get(p.draw) ?? 1) - 1;
  if (left) draws.set(p.draw, left);
  else {
    draws.delete(p.draw);
    drawsAdded++;
  }
}

/** The action for one chat's Body: `use:emote={f}` on a plain emote's wrapper, in a line that also has
 *  other parts (links, mentions, emoji, emotes with more on them). */
export function plainEmote(own: Draw) {
  return (el: HTMLElement, f: EmoteFragment) => {
    enlist(el, f, own, emoteView(own));
    return {
      update(f: EmoteFragment) {
        untrack(() => {
          const p = plains.get(el);
          if (!p) return;
          p.f = f;
          holdCard(el, f);
          draw(el, p, emoteView(own));
        });
      },
      destroy: () => release(el),
    };
  };
}

/** Fills `box` with the text and the emotes: no state, effects or comment anchors per part. An emote that
 *  doesn't show writes its name, as ChatEmote does. Text pieces next to each other are one text node. */
function fill(box: HTMLElement, fs: readonly Fragment[], mask: string, own: Draw): void {
  for (const el of box.querySelectorAll<HTMLElement>(':scope > .emote-wrap')) release(el);
  box.textContent = '';
  const v = emoteView(own);
  const doc = box.ownerDocument;
  let text = '';
  for (let i = 0; i < fs.length; i++) {
    const f = fs[i];
    if (f.t === 'text') text += f.text;
    else if (f.t !== 'emote') continue;
    else if (mask[i] !== '1') text += f.name;
    else {
      if (text) box.append(text);
      text = '';
      const el = doc.createElement('span');
      el.className = 'emote-wrap';
      el.setAttribute('role', 'button');
      el.tabIndex = -1;
      el.dataset.emote = '';
      const img = doc.createElement('img');
      img.className = 'emote';
      img.loading = 'lazy';
      img.decoding = imgDecoding();
      el.append(img);
      box.append(el);
      enlist(el, f, own, v);
    }
  }
  if (text) box.append(text);
}

/** V114-M50 The action for a body of plain parts only (Body.svelte): `use:run={[fragments, mask]}`. Drawn
 *  again only when the fragments or which emotes show change; settings redraw the emotes in place. */
export function plainRun(own: Draw) {
  return (box: HTMLElement, [fs, mask]: [readonly Fragment[], string]) => {
    fill(box, fs, mask, own);
    return {
      update([nfs, nmask]: [readonly Fragment[], string]) {
        if (nfs === fs && nmask === mask) return;
        fs = nfs;
        mask = nmask;
        untrack(() => fill(box, fs, mask, own));
      },
      destroy() {
        for (const el of box.querySelectorAll<HTMLElement>(':scope > .emote-wrap')) release(el);
      },
    };
  };
}

/** The mask for `plainRun` (plainLook.ts runMask) with the emote switches. */
export function runMask(fs: readonly Fragment[], marked: (i: number) => boolean, giant: number): RunMask {
  return maskOf(fs, marked, giant, showsEmote);
}
