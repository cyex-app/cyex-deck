<!-- V118-92 While Tab completes a word: the emote it became and the ones the next Tabs bring, over
     the message box. A click takes one. Nothing moves: Tab repeats faster than motion could follow. -->
<script lang="ts">
  import { glass } from '../../design/glass';
  import { density } from '../../lib/density.svelte';
  import { formatNumber } from '../../lib/format';
  import { floating } from '../../lib/place';
  import { settings } from '../../lib/settings.svelte';
  import type { EmoteName } from './suggestions';
  import { stripSteps, wrap } from './tabStrip';
  import { emoteImg } from './urls';

  interface Props {
    items: readonly string[];
    index: number;
    /** The emotes among them, by name. */
    emotes: ReadonlyMap<string, EmoteName>;
    /** The message box's row. */
    anchor: HTMLElement | undefined;
    onpick: (index: number) => void;
  }

  let { items, index, emotes, anchor, onpick }: Props = $props();
  const theme = $derived(settings.v.appearance.theme);
  const places = $derived(stripSteps(items.length).map((step) => ({ step, at: wrap(index, step, items.length) })));
  const src = (e: EmoteName) => emoteImg(e.provider, e.id, theme, { animated: e.animated, scale: density.scale }).src;
</script>

<div class="tab-strip" data-frost use:glass={{ blur: 8 }} role="group" aria-label="Tab completions" use:floating={{ anchor, side: 'above', gap: 4 }}>
  <div class="places">
    {#each places as { step, at } (at)}
      {@const name = items[at]}
      {@const emote = emotes.get(name)}
      <button
        class="place"
        class:on={step === 0}
        tabindex="-1"
        aria-label={name}
        aria-current={step === 0 ? 'true' : undefined}
        onmousedown={(e) => {
          e.preventDefault();
          onpick(at);
        }}
      >
        {#if emote}<img src={src(emote)} alt="" />{:else}<span class="word">{name}</span>{/if}
      </button>
    {/each}
  </div>
  <div class="name"><bdi>{items[index]}</bdi><span class="count">{formatNumber(index + 1)}/{formatNumber(items.length)}</span></div>
</div>

<style>
  .tab-strip {
    position: fixed;
    z-index: var(--z-popover);
    max-width: 280px;
    padding: 4px;
    background: var(--elevated);
    border: 1px solid var(--border-strong);
    border-radius: var(--r-surface);
    box-shadow: var(--shadow-pop);
  }
  .places {
    display: flex;
    justify-content: center;
    gap: 2px;
  }
  .place {
    display: grid;
    place-items: center;
    flex: none;
    width: 44px;
    height: 40px;
    padding: 4px;
    background: none;
    border: 0;
    border-radius: var(--r-inner-3);
  }
  .place.on {
    width: 72px;
    background: var(--accent-dim);
  }
  .place:not(.on):hover {
    background: var(--row-hover);
  }
  .place img {
    width: 100%;
    height: 32px;
    object-fit: contain;
  }
  .word {
    max-width: 100%;
    overflow: hidden;
    color: var(--muted);
    font-size: 0.75rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  /* The width of the pictures, so a long name never widens it. */
  .name {
    display: flex;
    gap: 8px;
    align-items: baseline;
    justify-content: center;
    width: 0;
    min-width: 100%;
    padding: 4px 4px 2px;
    font-size: 0.8rem;
  }
  .name bdi {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .count {
    flex: none;
    color: var(--dim);
    font-size: 0.75rem;
    font-variant-numeric: tabular-nums;
  }
</style>
