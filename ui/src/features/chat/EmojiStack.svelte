<!-- V117-27 One emoji with zero-width emotes (7TV, cyex.tv) drawn on top, laid out like ChatEmote's stack:
     the emoji is the base picture, the layers sit centred over it at its height. A layer turned off
     (2.3, E4) is dropped; with none left it is the bare emoji. The emoji shows even where its picture
     is missing (EmojiImg falls back to the character). -->
<script lang="ts">
  import { imgDecoding } from '../../lib/platform';
  import type { Fragment } from '../../ipc/bindings/Fragment';
  import type { Layer } from '../../ipc/bindings/Layer';
  import { plusNames } from '../emotes/plus';
  import { inStep } from '../emotes/phase';
  import { getEmoteDraw } from '../emotes/emoteDraw';
  import { emojiCardJson, emojiLayers, emojiTip, EMOJI_BASE } from './emojiStack';
  import EmojiImg from './EmojiImg.svelte';
  import { pictureLook } from './plainLook';
  import { emoteView, liveSeen, moveWhenIn, pictureLoaded, showsEmote } from './plainEmote.svelte';

  let { f }: { f: Extract<Fragment, { t: 'emoji' }> } = $props();

  const draw = getEmoteDraw();
  const layers = $derived(emojiLayers(f.stack, showsEmote));
  const hint = $derived(plusNames(layers.flatMap((l) => l.codes ?? []), layers.some((l) => l.post != null)));
</script>

{#snippet picture(e: Layer)}
  {@const p = pictureLook(e, emoteView(draw), liveSeen, { classes: e.post != null ? 'tvm-over' : '', on: EMOJI_BASE })}
  <img
    class={p.className}
    src={p.src}
    alt={p.alt}
    onload={(ev) => pictureLoaded(ev.currentTarget as HTMLImageElement, p, e, EMOJI_BASE)}
    style={p.style}
    loading="lazy"
    decoding={imgDecoding()}
    use:inStep={p.inStep}
    use:moveWhenIn={p}
  />
{/snippet}

{#if layers.length === 0}<span class="emoji" data-emoji={f.text}><EmojiImg char={f.text} /></span>{:else}<span
    class="emote-wrap stack on-emoji"
    role="button"
    tabindex="-1"
    data-emote={emojiCardJson(layers)}
    data-emoji={f.text}
    data-tip={emojiTip(f.text, layers)}
    data-hint={hint || undefined}
    ><span class="emoji-base"><EmojiImg char={f.text} /></span>{#each layers as l, i (i)}{@render picture(l)}{/each}</span
  >{/if}
