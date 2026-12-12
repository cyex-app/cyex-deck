// V114-M50 What a plain emote in a chat line shows: the same picture, classes, style and tip that
// ChatEmote.svelte gives one, worked out without any reactive state of its own (plainEmote.svelte.ts
// draws it). Plain: no zero-width emotes on it, no modifiers, no cyex.tv codes, nothing typed before or
// after it, not unlisted. Most emotes in chat are.

import type { Fragment } from '../../ipc/bindings/Fragment';
import type { Layer } from '../../ipc/bindings/Layer';
import type { Provider } from '../../ipc/bindings/Provider';
import type { Theme } from '../../ipc/bindings/Theme';
import { PROVIDER_NAMES, emoteRatio, type ModLook } from '../emotes/emotes.ts';
import { moves } from '../emotes/phase.ts';
import { plusLook, type PlusLook } from '../emotes/plus.ts';
import { sizeShare } from '../emotes/drawSize.ts';
import { emoteDrawPx, emoteFileScale } from '../emotes/emoteFile.ts';
import { emoteImg, emoteLarge } from './urls.ts';
import { plainText } from '../emotes/emoji/split.ts';

export type EmoteFragment = Extract<Fragment, { t: 'emote' }>;

/** Drawn the cheap way: nothing on it, before or after it. */
export function isPlain(f: EmoteFragment): boolean {
  return !f.stack?.length && !f.mods && !f.codes?.length && !f.pre && !f.post && !f.unlisted;
}

/** What every emote of a chat draws with: the window's and the chat's settings. */
export interface PlainView {
  theme: Theme;
  /** E2 Still frames (window not focused). */
  still: boolean;
  dpr: number;
  /** Emote scale, 1 = 100 % (emoteDraw.ts). */
  scale: number;
  /** chat.emoteSameHeight */
  same: boolean;
}

/** What was learned about pictures once they loaded (smiley.ts, drawSize.ts). */
export interface Seen {
  /** A Twitch smiley's 1x height. */
  smiley: (id: string) => number | undefined;
  /** A small 7TV, BTTV or FFZ picture's share of a full emote (`provider:id`). */
  small: (key: string) => number | undefined;
  /** V114-02 A moving picture already in. */
  loaded: (url: string) => boolean;
}

/** One picture of an emote: what its `<img>` gets. */
export interface PictureLook {
  /** The picture shown now. */
  src: string;
  /** The picture to show once it's in; `src` unless that's the still of a moving one not loaded yet. */
  moving: string;
  className: string;
  style: string;
  alt: string;
  /** C7 A modifier moves it: in step with the wall clock (phase.ts). */
  inStep: boolean;
}

/** How ChatEmote draws one picture. `classes`: the base's modifier classes; V111-20 `fx`: its modifiers;
 *  `copy`: FFZ Slide's second picture; V111-44 `on`: the base under a zero-width emote, whose height it
 *  takes; 1.42 `giant`: drawn 112 px tall; V111-01 `bare`: no alt text. */
export interface PictureAs {
  classes?: string;
  fx?: ModLook | null;
  copy?: boolean;
  on?: Layer | null;
  giant?: boolean;
  bare?: boolean;
}

/** V114-43 Width over height as drawn without cyex.tv's codes. */
function own(e: Layer, fx: ModLook | null): number {
  return fx?.ratio ?? (e.size && e.size[1] > 0 ? e.size[0] / e.size[1] : 1);
}

/** V114-M50 One picture of an emote as ChatEmote.svelte drew it with a dozen `{@const}` and directives. */
export function pictureLook(e: Layer, v: PlainView, seen: Seen, as: PictureAs = {}): PictureLook {
  const { classes = '', fx = null, copy = false, on = null, giant = false, bare = false } = as;
  const plus: PlusLook = plusLook(e.codes, own(e, fx));
  const base = on ?? e;
  // V113-25 A sharper file for emotes drawn bigger than their 1x file; V113-27 by the provider's own
  // height, a zero-width emote takes its base's. 1.42 A gigantified emote is 112 px tall (Body.svelte).
  const drawn = giant ? 112 : emoteDrawPx(base.provider, v.scale, v.same);
  const scale = emoteFileScale(v.dpr, e.provider, drawn);
  const img = emoteImg(e.provider, e.id, v.theme, { animated: e.animated, still: v.still, scale }).src;
  // V114-02 A moving emote shows its still until its file is in (firstLoop.svelte.ts).
  const held = e.animated && !v.still ? emoteImg(e.provider, e.id, v.theme, { animated: true, still: true, scale }).src : img;
  const src = img === held || seen.loaded(img) ? img : held;
  const sh = e.provider === 'twitch' ? seen.smiley(e.id) : undefined;
  // V111-44 Share of a full emote's height: shorter when wider than 3:1 or small (drawSize.ts).
  const eh = Math.min(sizeShare(base.provider, base.size), seen.small(`${base.provider}:${base.id}`) ?? 1);
  const c7 = fx?.animation ? (copy ? fx.animation.replace('emote-slide ', 'emote-slide-2 ') : fx.animation) : '';
  const anim = [c7, plus.animation].filter(Boolean).join(', ');
  let className = ['emote', classes, plus.classes].filter(Boolean).join(' ');
  if (base.provider === 'bttv' || base.provider === 'twitch') className += ' p-28';
  if (sh !== undefined) className += ' smiley';
  if (anim) className += ' fx-move';
  if (eh < 1) className += ' short';
  let style = `aspect-ratio: ${plus.ratio ? `${plus.ratio} / 1` : fx?.ratio ? `${fx.ratio} / 1` : emoteRatio(e.size)};`;
  if (plus.height !== 1) style += ` --tvh: ${plus.height};`;
  if (anim) style += ` --fx-anim: ${anim};`;
  if (sh !== undefined) style += ` --sh: ${sh}px;`;
  if (eh < 1) style += ` --eh: ${eh};`;
  return {
    src,
    moving: img,
    className,
    style,
    alt: bare || copy ? '' : `${e.name}${e.post ?? ''}`,
    inStep: moves(classes) || plus.animation !== '',
  };
}

export interface PlainLook extends PictureLook {
  tip: string;
  tipImg: string;
  hint: string;
}

export function plainLook(f: EmoteFragment, v: PlainView, seen: Seen): PlainLook {
  return {
    ...pictureLook(f, v, seen),
    tip: f.name,
    tipImg: emoteLarge(f.provider, f.id, v.theme, { animated: f.animated, still: v.still }),
    hint: PROVIDER_NAMES[f.provider],
  };
}

/** A body that is all plain text and plain emotes (plainEmote.svelte.ts plainRun): which emotes show as
 *  pictures, '1' or '0' per fragment; `null` when some part needs its component. */
export type RunMask = string | null;

/** The mask, or null for a body with text with emoji or marked words (`marked`), links, mentions, an
 *  emote with more on it or the gigantified one (`giant`). `shows`: the emote switches and hidden ones. */
export function maskOf(fs: readonly Fragment[], marked: (i: number) => boolean, giant: number, shows: (provider: Provider, id: string) => boolean): RunMask {
  let mask = '';
  for (let i = 0; i < fs.length; i++) {
    const f = fs[i];
    if (f.t === 'text') {
      if (!plainText(f.text) || marked(i)) return null;
      mask += '0';
    } else if (f.t === 'emote') {
      if (i === giant || !isPlain(f)) return null;
      mask += shows(f.provider, f.id) ? '1' : '0';
    } else return null;
  }
  return mask;
}

/** 1.41 What an emote's card opens for, as the delegated click reads it (lineEvents.ts emoteAt). */
export function cardJson(f: EmoteFragment, giant = false): string {
  return JSON.stringify({
    emote: { provider: f.provider, id: f.id, name: f.name, animated: f.animated, size: f.size },
    stack: f.stack ?? [],
    ...(giant && { giant: true }),
  });
}
