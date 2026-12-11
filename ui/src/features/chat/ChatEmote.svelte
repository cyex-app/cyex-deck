<!-- One emote in a chat line, with zero-width emotes stacked on top and modifiers (C7).
     Shown as its name when its kind is turned off (2.3), it's unlisted and hidden (2.4) or
     the user hid it (E4). Clicks and the bigger hover picture (E6) go through the list.
     One picture URL per emote and moving modifiers on one clock keep copies in step (V105-08).
     V114-02 A moving emote shows its still until its file is in, then moves from its first frame.
     V114-43 cyex.tv modifiers (`KEKW+w`, plus.ts): sizes, flips and moves on the picture; `o` ones
     sit on the emote before, bottom-aligned, taking no width. -->
<script lang="ts">
  import type { Fragment } from '../../ipc/bindings/Fragment';
  import type { Layer } from '../../ipc/bindings/Layer';
  import type { Provider } from '../../ipc/bindings/Provider';
  import { focus } from '../../lib/focus.svelte';
  import { density } from '../../lib/density.svelte';
  import { settings } from '../../lib/settings.svelte';
  import { cyextvOn } from '../../lib/cyextv';
  import { PROVIDER_NAMES, emoteRatio, modLook, type ModLook } from '../emotes/emotes';
  import { plusLook, plusNames, type PlusLook } from '../emotes/plus';
  import { hidden } from '../emotes/hidden.svelte';
  import { inStep, moves } from '../emotes/phase';
  import { fetchMoving, firstLoop } from '../emotes/firstLoop.svelte';
  import { emoteImg, emoteLarge } from './urls';
  import { isSmiley, smiley1x, smileys } from '../emotes/smiley';
  import { height1x, sizeShare, smallSeen, smallShare } from '../emotes/drawSize';
  import { emoteDrawPx, emoteFileScale } from '../emotes/emoteFile';
  import type { Scale } from '../../lib/scale';
  import { getEmoteDraw } from '../emotes/emoteDraw';

  type EmoteFragment = Extract<Fragment, { t: 'emote' }>;

  /** `giant`: 1.42 the emote this message gigantified, for the card. `bare`: V111-01 an emote-change line's
   *  picture, its name already in the line's text: nothing when hidden, no alt text. */
  let { f, giant = false, bare = false }: { f: EmoteFragment; giant?: boolean; bare?: boolean } = $props();

  const c = $derived(settings.v.chat);
  const theme = $derived(settings.v.appearance.theme);
  const still = $derived(focus.still);
  /** V113-25 A sharper file for emotes drawn bigger than their 1x file (emote scale, text size).
   *  V113-27 By the provider's own height; a zero-width emote takes its base's height. */
  const draw = getEmoteDraw();
  const sizes = $derived(draw?.() ?? { scale: c.emoteSize / 100 });
  function fileFor(e: Layer, on: Layer | null): Scale {
    // 1.42 A gigantified emote is 112 px tall (Body.svelte), whatever the sizes.
    const drawn = giant ? 112 : emoteDrawPx((on ?? e).provider, sizes.scale, c.emoteSameHeight);
    return emoteFileScale(density.dpr(), e.provider, drawn);
  }

  function shows(provider: Provider, id: string): boolean {
    // V110-E13 Each service has its own switch.
    const on = { twitch: c.twitchEmotes, seventv: c.seventvEmotes, bttv: c.bttvEmotes, ffz: c.ffzEmotes, cyextv: cyextvOn(c.cyextvEmotes) }[provider];
    if (!on) return false;
    return !hidden.has(provider, id);
  }

  /** V110-N18 A Twitch smiley draws a bit smaller; known after its first picture loads. */
  function smiley(img: HTMLImageElement, id: string) {
    const src = img.currentSrc || img.src;
    if (!isSmiley(src, img.naturalHeight)) return;
    // V113-27 Drawn at its own 1x height (emotes.css --sh).
    const h = smiley1x(src, img.naturalHeight) ?? 18;
    smileys.set(id, h);
    img.style.setProperty('--sh', `${h}px`);
    img.classList.add('smiley');
  }

  /** V111-44 A 7TV, BTTV or FFZ picture smaller than a full emote draws at its own size; the
   *  zero-width emotes on it follow, so they stay over it. */
  function small(img: HTMLImageElement, e: Layer) {
    const h = height1x(e.provider, img.currentSrc || img.src, img.naturalHeight);
    const share = h == null ? null : smallShare(e.provider, h);
    if (share == null) return;
    smallSeen.set(`${e.provider}:${e.id}`, share);
    const now = Math.min(sizeShare(e.provider, e.size), share);
    for (const el of img.closest('.emote-wrap')?.querySelectorAll<HTMLElement>('img.emote') ?? [img]) {
      el.style.setProperty('--eh', String(now));
      el.classList.toggle('short', now < 1);
    }
  }

  /** V111-44 Share of a full emote's height: shorter when wider than 3:1 or small (drawSize.ts). */
  function share(e: Layer): number {
    return Math.min(sizeShare(e.provider, e.size), smallSeen.get(`${e.provider}:${e.id}`) ?? 1);
  }

  const visible = $derived(shows(f.provider, f.id) && !(f.unlisted && c.unlistedEmotes === 'hide'));
  /** V111-20 BTTV and FFZ effects, unless turned off: then BTTV's words show as typed. */
  const look = $derived(modLook(c.emoteEffects ? f.mods : undefined, f.size));
  const pre = $derived(c.emoteEffects && visible ? '' : (f.pre ?? ''));
  const layers = $derived((f.stack ?? []).filter((l) => shows(l.provider, l.id)));
  /** V114-43 Width over height as drawn without cyex.tv's codes. */
  const own = (e: Layer, fx: ModLook | null = null) => fx?.ratio ?? (e.size && e.size[1] > 0 ? e.size[0] / e.size[1] : 1);
  /** V114-43 The names of every cyex.tv code on it and on what sits on it, for the tip. */
  const plusTip = $derived(plusNames([...(f.codes ?? []), ...layers.flatMap((l) => l.codes ?? [])], layers.some((l) => l.post != null)));
  const card = $derived(
    JSON.stringify({
      emote: { provider: f.provider, id: f.id, name: f.name, animated: f.animated, size: f.size },
      stack: f.stack ?? [],
      ...(giant && { giant: true }),
    }),
  );
</script>

<!-- V111-20 `fx`: the base emote's modifiers. `copy`: FFZ Slide's second picture, right behind the first.
     V111-44 `on`: the base under a zero-width emote, whose height it takes. -->
{#snippet picture(e: Layer, classes: string, fx: ModLook | null = null, copy = false, on: Layer | null = null, plus: PlusLook = plusLook(e.codes, own(e, fx)))}
  {@const img = emoteImg(e.provider, e.id, theme, { animated: e.animated, still, scale: fileFor(e, on) })}
  {@const held = e.animated && !still ? emoteImg(e.provider, e.id, theme, { animated: true, still: true, scale: fileFor(e, on) }).src : img.src}
  {@const src = firstLoop(img.src, held)}
  {@const eh = share(on ?? e)}
  {@const c7 = fx?.animation ? (copy ? fx.animation.replace('emote-slide ', 'emote-slide-2 ') : fx.animation) : ''}
  {@const anim = [c7, plus.animation].filter(Boolean).join(', ')}
  <img
    class="emote {classes} {plus.classes}"
    class:p-28={(on ?? e).provider === 'bttv' || (on ?? e).provider === 'twitch'}
    class:smiley={e.provider === 'twitch' && smileys.has(e.id)}
    class:fx-move={anim !== ''}
    class:short={eh < 1}
    {src}
    alt={bare || copy ? '' : `${e.name}${e.post ?? ''}`}
    aria-hidden={copy ? 'true' : undefined}
    onload={(ev) => {
      // A line dropped while its picture loaded (scrolled out, chat resumed): its state is gone
      // (Svelte's derived_inert), and the size it would note is for a picture no one sees.
      if (!(ev.currentTarget as HTMLElement).isConnected) return;
      if (src !== img.src) fetchMoving(img.src);
      return e.provider === 'twitch' ? smiley(ev.currentTarget as HTMLImageElement, e.id) : !on && small(ev.currentTarget as HTMLImageElement, e);
    }}
    style:aspect-ratio={plus.ratio ? `${plus.ratio} / 1` : fx?.ratio ? `${fx.ratio} / 1` : emoteRatio(e.size)}
    style:--tvh={plus.height !== 1 ? String(plus.height) : undefined}
    style:--fx-anim={anim || undefined}
    style:--sh={e.provider === 'twitch' && smileys.has(e.id) ? `${smileys.get(e.id)}px` : undefined}
    style:--eh={eh < 1 ? String(eh) : undefined}
    onerror={bare ? (ev) => ((ev.currentTarget as HTMLImageElement).hidden = true) : undefined}
    loading="lazy"
    decoding="async"
    use:inStep={moves(classes) || plus.animation !== ''}
  />
{/snippet}

{#if !visible}{#if !bare}{pre}{f.name}{f.post ?? ''}{/if}{#if !bare}{#each f.stack ?? [] as l, i (i)}{' '}{l.name}{l.post ?? ''}{/each}{/if}{:else}
  {@const unlisted = f.unlisted && c.unlistedEmotes === 'blur'}
  {@const base = `${look.classes}${unlisted ? ' unlisted' : ''}`}
  {pre}<span
    class:stack={layers.length > 0}
    class="emote-wrap"
    role="button"
    tabindex="-1"
    data-emote={card}
    data-unlisted={f.unlisted ? '' : undefined}
    data-tip={[c.emoteEffects && f.pre?.trim(), f.name, ...layers.map((l) => l.name)].filter(Boolean).join(' ')}
    data-tip-img={emoteLarge(f.provider, f.id, theme, { animated: f.animated, still })}
    data-hint={[PROVIDER_NAMES[f.provider], plusTip].filter(Boolean).join(' · ')}
    >{#if look.slide}<span class="slide-box">{@render picture(f, base, look)}{@render picture(f, base, look, true)}</span
      >{:else}{@render picture(f, base, look)}{/if}{#each layers as l, i (i)}{@render picture(l, l.post != null ? 'tvm-over' : '', null, false, f)}{/each}</span
  >
{/if}

<style>
  .emote-wrap {
    cursor: pointer;
  }
</style>
