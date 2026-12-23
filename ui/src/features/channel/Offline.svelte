<!-- The stream side while the channel is offline: its videos and clips are a click away,
     over the channel's offline picture, dimmed (V101-22), or its cyex.tv screen (V118-34): then the card is
     one row at the bottom left, clear of what the channel made. -->
<script lang="ts">
  import Icon from '../../components/Icon.svelte';
  import { tooltip } from '../../components/tooltip.svelte';
  import type { ChannelInfo } from '../../ipc/bindings/ChannelInfo';
  import type { Tile } from '../../ipc/bindings/Tile';
  import type { Page } from '../player/players.svelte';
  import StoryRing from '../player/StoryRing.svelte';
  import OfflineScreen from './OfflineScreen.svelte';
  import { BASE, reduced } from '../../lib/motion';
  import { whoText } from '../../lib/who.svelte';

  interface Props {
    tile: Tile;
    info: ChannelInfo | undefined;
    /** A clip or story plays over it. */
    covered?: boolean;
    onpage: (p: Page) => void;
    onstories: () => void;
  }

  let { tile, info, covered = false, onpage, onstories }: Props = $props();

  let card = $state<HTMLElement>();
  /** V118-34 The screen shows / has its play button at the bottom right. */
  let low = $state(false);
  let asks = $state(false);

  // The centred card fades out where it was while the row fades in with the screen. Back is at once.
  $effect.pre(() => {
    if (!low || !card || reduced()) return;
    const ghost = card.cloneNode(true) as HTMLElement;
    ghost.inert = true;
    ghost.classList.add('ghost');
    ghost.classList.remove('low');
    card.after(ghost);
    ghost.animate({ opacity: [1, 0] }, { duration: BASE, fill: 'forwards' }).onfinish = () => ghost.remove();
    return () => ghost.remove();
  });
</script>

<div class="offline" style:--picture={info?.offlineImage ? `url("${info.offlineImage}")` : null}>
  <!-- Only once Twitch said it's offline: before the first live check nobody knows. -->
  {#if info && !info.stream}
    {#key tile.channel.id}<OfflineScreen channelId={tile.channel.id} {covered} bind:up={low} bind:asks />{/key}
  {/if}
  <div class="card" class:low class:asks bind:this={card}>
    <StoryRing
      channelId={tile.channel.id}
      account={tile.account}
      avatar={info?.avatar}
      name={tile.channel.name}
      login={tile.channel.login}
      size={low ? 40 : 72}
      onopen={onstories}
    />
    <span class="who"><span class="name">{whoText(tile.channel.login, tile.channel.name)}</span>{' '}<span class="is">is offline</span></span>
    <div class="go">
      <button aria-label="Videos" use:tooltip={'Videos'} onclick={() => onpage({ kind: 'videos' })}><Icon name="film" size={14} /><span class="t cap-text">Videos</span></button>
      <button aria-label="Clips" use:tooltip={'Clips'} onclick={() => onpage({ kind: 'clips' })}><Icon name="clapper" size={14} /><span class="t cap-text">Clips</span></button>
      <button aria-label="About" use:tooltip={'About'} onclick={() => onpage({ kind: 'about' })}><Icon name="info" size={14} /><span class="t cap-text">About</span></button>
    </div>
  </div>
</div>

<style>
  .offline {
    position: relative;
    flex: 1;
    container-type: size;
    display: flex;
    overflow: hidden;
    background:
      linear-gradient(var(--scrim-strong), var(--scrim-strong)),
      var(--picture, none) center / cover no-repeat,
      #000;
    color: var(--on-video-dim);
    text-align: center;
  }
  .card {
    position: relative;
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 12px;
  }
  /* A slim card (a small tile, or a narrow column): icons only. */
  @container (max-height: 190px) or (max-width: 230px) {
    .t {
      display: none;
    }
    .card {
      gap: 6px;
    }
  }
  .card.low {
    position: absolute;
    inset: auto 0 0;
    flex-direction: row;
    justify-content: flex-start;
    gap: 12px;
    padding: 12px 14px;
    color: var(--on-video);
    animation: low-in var(--base) var(--ease);
  }
  .card.low.asks {
    padding-right: 54px;
  }
  .low .who {
    display: flex;
    gap: 0.3em;
    min-width: 0;
    white-space: nowrap;
  }
  /* A long name is cut at its own end, right to left ones too. */
  .low .name {
    overflow: hidden;
    text-overflow: ellipsis;
    unicode-bidi: plaintext;
  }
  .low .is,
  .low .go,
  .low > :global(:first-child) {
    flex: none;
  }
  .card:global(.ghost) {
    position: absolute;
    inset: 0;
  }
  @keyframes low-in {
    from {
      opacity: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .card.low {
      animation: none;
    }
  }
  .go {
    display: flex;
    gap: 6px;
  }
  /* Too short for the buttons: the tab header's Videos, Clips and About still are. */
  @container (max-height: 124px) {
    .go {
      display: none;
    }
  }
  /* V118-34 The row: icons only, then no buttons, then the name alone beside the avatar. */
  @container (max-width: 500px) {
    .low .t {
      display: none;
    }
  }
  @container (max-width: 320px) {
    .low .go {
      display: none;
    }
  }
  @container (max-width: 210px) {
    .low .is {
      display: none;
    }
  }
  @container (max-height: 124px) {
    .card.low {
      padding-block: 8px;
    }
  }
  @container (max-height: 55px) {
    .low > :global(:first-child) {
      display: none;
    }
  }
  button {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px 9px;
    /* The label is trimmed to cap height: the height stays a line plus padding. */
    min-height: calc(1lh + 10px);
    background: color-mix(in srgb, var(--on-video) 8%, transparent);
    /* V110-F90 Forced colours draws this edge; otherwise it's invisible. */
    border: 1px solid transparent;
    border-radius: var(--r-control);
    color: var(--on-video);
  }
  button:hover {
    background: color-mix(in srgb, var(--on-video) 16%, transparent);
  }
</style>
