<!-- One emote in a chat line, with zero-width emotes stacked on top and modifiers (C7).
     Shown as its name when its kind is turned off (2.3), it's unlisted and hidden (2.4) or
     the user hid it (E4). V114-M50 A plain emote is drawn by Body.svelte without this (plainEmote.svelte.ts);
     the card's data is made on click (cardData.ts). Clicks and the bigger hover picture (E6) go through the list.
     One picture URL per emote and moving modifiers on one clock keep copies in step (V105-08).
     V114-02 A moving emote shows its still until its file is in, then moves from its first frame.
     V114-43 cyex.tv modifiers (`KEKW+w`, plus.ts): sizes, flips and moves on the picture; `o` ones
     sit on the emote before, bottom-aligned, taking no width. -->
<script lang="ts">
  import { imgDecoding } from '../../lib/platform';
  import type { Fragment } from '../../ipc/bindings/Fragment';
  import type { Layer } from '../../ipc/bindings/Layer';
  import { focus } from '../../lib/focus.svelte';
  import { settings } from '../../lib/settings.svelte';
  import { PROVIDER_NAMES, modLook, type ModLook } from '../emotes/emotes';
  import { plusNames } from '../emotes/plus';
  import { inStep } from '../emotes/phase';
  import { emoteLarge } from './urls';
  import { getEmoteDraw } from '../emotes/emoteDraw';
  import { emoteCard } from './cardData';
  import { pictureLook } from './plainLook';
  import { emoteView, liveSeen, moveWhenIn, pictureLoaded, showsEmote } from './plainEmote.svelte';

  type EmoteFragment = Extract<Fragment, { t: 'emote' }>;

  /** `giant`: 1.42 the emote this message gigantified, for the card. `bare`: V111-01 an emote-change line's
   *  picture, its name already in the line's text: nothing when hidden, no alt text. */
  let { f, giant = false, bare = false }: { f: EmoteFragment; giant?: boolean; bare?: boolean } = $props();

  /** V113-25 The chat's own sizes, if it has them (emoteDraw.ts). */
  const draw = getEmoteDraw();
  const visible = $derived(showsEmote(f.provider, f.id) && !(f.unlisted && settings.v.chat.unlistedEmotes === 'hide'));
  /** V111-20 BTTV and FFZ effects, unless turned off: then BTTV's words show as typed. */
  const look = $derived(modLook(settings.v.chat.emoteEffects ? f.mods : undefined, f.size));
  const pre = $derived(settings.v.chat.emoteEffects && visible ? '' : (f.pre ?? ''));
  const layers = $derived((f.stack ?? []).filter((l) => showsEmote(l.provider, l.id)));

  /** V114-43 The names of every cyex.tv code on it and on what sits on it, for the tip. */
  function plusTip(): string {
    return plusNames([...(f.codes ?? []), ...layers.flatMap((l) => l.codes ?? [])], layers.some((l) => l.post != null));
  }

  function broken(ev: Event) {
    (ev.currentTarget as HTMLImageElement).hidden = true;
  }
</script>

<!-- V111-20 `fx`: the base emote's modifiers. `copy`: FFZ Slide's second picture, right behind the first.
     V111-44 `on`: the base under a zero-width emote, whose height it takes.
     V114-M50 One derived per picture (plainLook.ts pictureLook), was ten. -->
{#snippet picture(e: Layer, classes: string, fx: ModLook | null, copy: boolean, on: Layer | null)}
  {@const p = pictureLook(e, emoteView(draw), liveSeen, { classes, fx, copy, on, giant, bare })}
  <img
    class={p.className}
    src={p.src}
    alt={p.alt}
    aria-hidden={copy ? 'true' : undefined}
    onload={(ev) => pictureLoaded(ev.currentTarget as HTMLImageElement, p, e, on)}
    style={p.style}
    onerror={bare ? broken : undefined}
    loading="lazy"
    decoding={imgDecoding()}
    use:inStep={p.inStep}
    use:moveWhenIn={p}
  />
{/snippet}

{#if !visible}{#if !bare}{pre}{f.name}{f.post ?? ''}{/if}{#if !bare}{#each f.stack ?? [] as l, i (i)}{' '}{l.name}{l.post ?? ''}{/each}{/if}{:else}
  {@const unlisted = f.unlisted && settings.v.chat.unlistedEmotes === 'blur'}
  {@const base = `${look.classes}${unlisted ? ' unlisted' : ''}`}
  {pre}<span
    class:stack={layers.length > 0}
    class="emote-wrap"
    role="button"
    tabindex="-1"
    data-emote=""
    use:emoteCard={[f, giant]}
    data-unlisted={f.unlisted ? '' : undefined}
    data-tip={[settings.v.chat.emoteEffects && f.pre?.trim(), f.name, ...layers.map((l) => l.name)].filter(Boolean).join(' ')}
    data-tip-img={emoteLarge(f.provider, f.id, settings.v.appearance.theme, { animated: f.animated, still: focus.still })}
    data-hint={[PROVIDER_NAMES[f.provider], plusTip()].filter(Boolean).join(' · ')}
    >{#if look.slide}<span class="slide-box">{@render picture(f, base, look, false, null)}{@render picture(f, base, look, true, null)}</span
      >{:else}{@render picture(f, base, look, false, null)}{/if}{#each layers as l, i (i)}{@render picture(l, l.post != null ? 'tvm-over' : '', null, false, f)}{/each}</span
  >
{/if}

