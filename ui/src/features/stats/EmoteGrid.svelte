<!-- V115-ST11 Most used emotes: picture (the app's own URL builder, still frame), name, uses.
     V115-ST19 Compact tiles of one fixed width in a grid. Not `.emote`: that global class sizes
     chat emotes and squeezed the whole tile to one emote's height (the name went missing). -->
<script lang="ts">
  import { tooltip } from '../../components/tooltip.svelte';
  import type { Provider } from '../../ipc/bindings/Provider';
  import type { WatchEmote } from '../../ipc/stats';
  import { density } from '../../lib/density.svelte';
  import { formatNumber } from '../../lib/format';
  import { imgDecoding } from '../../lib/platform';
  import { settings } from '../../lib/settings.svelte';
  import { emoteImg } from '../chat/urls';
  import { emoteTip } from './emotes';

  interface Props {
    emotes: readonly WatchEmote[];
  }

  let { emotes }: Props = $props();

  const theme = $derived(settings.v.appearance.theme);
  const src = (e: WatchEmote) => emoteImg(e.provider as Provider, e.id, theme, { scale: density.scale, animated: true, still: true }).src;
</script>

<ul class="grid">
  {#each emotes as e (`${e.provider}:${e.id}`)}
    <li class="tile" use:tooltip={{ label: emoteTip(e) }}>
      <span class="pic"><img src={src(e)} alt="" loading="lazy" decoding={imgDecoding()} /></span>
      <span class="name cap-text clip">{e.name || '?'}</span>
      <span class="uses">{formatNumber(e.uses)}</span>
    </li>
  {/each}
</ul>

<style>
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, 92px);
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
    border-radius: var(--radius);
  }
  .pic {
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
  }
  img {
    max-width: 40px;
    max-height: 40px;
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
