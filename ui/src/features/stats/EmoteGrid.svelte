<!-- V115-ST11 Most used emotes: picture (the app's own URL builder, still frame), name, uses. -->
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
    <li class="emote" use:tooltip={{ label: emoteTip(e) }}>
      <img src={src(e)} alt={e.name} loading="lazy" decoding={imgDecoding()} />
      <span class="name">{e.name}</span>
      <span class="uses">{formatNumber(e.uses)}</span>
    </li>
  {/each}
</ul>

<style>
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(96px, 1fr));
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .emote {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    min-width: 0;
    padding: 8px 6px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }
  img {
    width: 32px;
    height: 32px;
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
    font-variant-numeric: tabular-nums;
  }
</style>
