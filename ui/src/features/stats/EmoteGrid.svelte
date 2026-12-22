<!-- V115-ST11 Most used emotes: picture (the app's own URL builder), name, uses.
     V115-ST24 The same file chat shows: moving when chat would move it (its `animated` flag,
     "Only move while the window is focused"), at a full chat emote's height and file scale,
     capped to the 40 px slot (a bigger file is drawn smaller, never a small one bigger).
     V115-ST19 Compact tiles of one fixed width in a grid. Not `.emote`: that global class sizes
     chat emotes and squeezed the whole tile to one emote's height (the name went missing). -->
<script lang="ts">
  import { tooltip } from '../../components/tooltip.svelte';
  import type { Provider } from '../../ipc/bindings/Provider';
  import type { WatchEmote } from '../../ipc/stats';
  import { density } from '../../lib/density.svelte';
  import { focus } from '../../lib/focus.svelte';
  import { formatNumber } from '../../lib/format';
  import { imgDecoding } from '../../lib/platform';
  import { settings } from '../../lib/settings.svelte';
  import { emoteImg } from '../chat/urls';
  import { emoteDrawPx, emoteFileScale } from '../emotes/emoteFile';
  import { emoteTip, tileHeight, tileMotion } from './emotes';

  interface Props {
    emotes: readonly WatchEmote[];
  }

  let { emotes }: Props = $props();

  const theme = $derived(settings.v.appearance.theme);
  const still = $derived(focus.still);
  const dpr = $derived(density.dpr());
  const drawPx = (e: WatchEmote) => emoteDrawPx(e.provider as Provider, settings.v.chat.emoteSize / 100, settings.v.chat.emoteSameHeight);
  const src = (e: WatchEmote) =>
    emoteImg(e.provider as Provider, e.id, theme, { ...tileMotion(e, still), scale: emoteFileScale(dpr, e.provider as Provider, drawPx(e)) }).src;
</script>

<ul class="grid">
  {#each emotes as e (`${e.provider}:${e.id}`)}
    <li class="tile" use:tooltip={{ label: emoteTip(e) }}>
      <span class="pic"><img src={src(e)} alt="" style:height="{tileHeight(drawPx(e))}px" loading="lazy" decoding={imgDecoding()} /></span>
      <span class="name cap-text clip">{e.name || '?'}</span>
      <span class="uses">{formatNumber(e.uses)}</span>
    </li>
  {/each}
</ul>

<style>
  .grid {
    display: grid;
    /* V115-ST26 One width for every tile, stretched a little so the last one ends on the column's edge. */
    grid-template-columns: repeat(auto-fill, minmax(92px, 1fr));
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .tile {
    display: grid;
    grid-template-rows: 40px auto auto;
    justify-items: center;
    gap: 6px;
    min-width: 0;
    padding: 10px 6px 8px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--r-surface);
  }
  .pic {
    display: grid;
    place-items: center;
    width: 100%;
    height: 40px;
  }
  img {
    width: auto;
    max-width: 100%;
    object-fit: contain;
  }
  .name {
    max-width: 100%;
    overflow: hidden;
    font-size: 0.8rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .uses {
    color: var(--muted);
    font-size: 0.75rem;
    line-height: 1;
    font-variant-numeric: tabular-nums;
  }
</style>
