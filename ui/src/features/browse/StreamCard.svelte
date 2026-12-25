<!-- A live channel as a card (1.6, 1.7): preview picture with viewers and uptime, then
     name, title and category. Hover shows the quick options. -->
<script lang="ts">
  import { imgDecoding } from '../../lib/platform';
  import EmojiText from '../../components/EmojiText.svelte';
  import Avatar from '../../components/Avatar.svelte';
  import Icon from '../../components/Icon.svelte';
  import { openMenu } from '../../components/menu.svelte';
  import type { ChannelCard } from '../../ipc/bindings/ChannelCard';
  import type { ContentLabel } from '../../ipc/bindings/ContentLabel';
  import type { GameRef } from '../../ipc/bindings/GameRef';
  import { formatShort } from '../../lib/format';
  import { tooltip } from '../../components/tooltip.svelte';
  import { cardClick, cardMenu } from './cardMenu';
  import { labelChip } from './labels';
  import { nowMinute } from '../../lib/clock.svelte';
  import { preview, uptimeShort } from './lists';
  import { type Nav, picked, PICKED_WORD } from './open.svelte';
  import QuickOpen from './QuickOpen.svelte';
  import { keys, warm } from './quickKeys.svelte';
  import { whoName, whoText } from '../../lib/who.svelte';

  interface Props {
    card: ChannelCard;
    nav: Nav;
    /** H4 */
    oncategory?: (game: GameRef) => void;
    ontag?: (tag: string) => void;
    /** Inside a category, its name is left out. */
    showGame?: boolean;
    /** V114-28 Twitch's content labels of the stream, when the list has them. */
    labels?: ContentLabel[];
  }

  let { card, nav, oncategory, ontag, showGame = true, labels }: Props = $props();

  const chip = $derived(labelChip(labels));

  const stream = $derived(card.stream!);
  const click = $derived(cardClick(nav, card));
  const isPicked = $derived(picked.has(card.id));
  const started = $derived(Date.parse(stream.startedAt));
  // V115-H2 The quick buttons are built on first hover or focus (or while the keyboard is in use).
  let hot = $state(false);
</script>

<div class="card" class:picked={isPicked} use:warm={() => (hot = true)}>
  <button
    class="pic"
    aria-label={isPicked ? `Remove ${whoText(card.login, card.name)} from multi-view` : picked.selecting ? `Add ${whoText(card.login, card.name)} to multi-view` : `Open ${whoText(card.login, card.name)}`}
    onclick={click.onclick}
    onauxclick={click.onauxclick}
    onmousedown={click.onmousedown}
    oncontextmenu={(e) => (e.preventDefault(), openMenu(e, cardMenu(nav, card)))}
  >
    <img src={preview(card.login, 440, 248, nowMinute())} alt="" loading="lazy" decoding={imgDecoding()} />
    {#if isPicked}
      <!-- V118-83 A quiet placeholder; a click takes it out again. -->
      <span class="queued">
        <span class="queued-name">{whoName(card.login, card.name)}</span>
        <span class="queued-word">{PICKED_WORD}</span>
        <span class="queued-undo"><Icon name="undo" size={13} />Undo</span>
      </span>
    {/if}
    {#if stream.rerun || chip}
      <span class="badges">
        {#if stream.rerun}<span class="tag rerun">Rerun</span>{/if}
        {#if chip}<span class="tag label" use:tooltip={{ label: chip.hint }}>{chip.text}</span>{/if}
      </span>
    {/if}
    <span class="tag viewers">{formatShort(stream.viewers)} {stream.viewers === 1 ? 'viewer' : 'viewers'}</span>
    {#if started}<span class="tag uptime">{uptimeShort(stream.startedAt, nowMinute())}</span>{/if}
  </button>
  <div class="quick">{#if (hot || keys.on) && !isPicked && !picked.selecting}<QuickOpen channel={card} {nav} />{/if}</div>
  <div class="info">
    <Avatar src={card.avatar} name={card.name} size={32} />
    <div class="text">
      <span class="name" title={whoText(card.login, card.name)}>{whoName(card.login, card.name)}</span>
      <span class="title" title={stream.title}>{#if stream.title}<EmojiText text={stream.title} />{:else}Untitled{/if}</span>
      {#if showGame && stream.game}
        {#if oncategory}
          <button class="game link" onclick={() => oncategory(stream.game!)}>{stream.game.name}</button>
        {:else}
          <span class="game">{stream.game.name}</span>
        {/if}
      {/if}
      {#if ontag && stream.tags.length}
        <div class="tags">
          <!-- V115-07 By place: a stream can carry the same tag twice, and a repeated key took the whole list down. -->
          {#each stream.tags.slice(0, 3) as t, i (i)}
            <button class="chip" title={t} onclick={() => ontag(t)}>{t}</button>
          {/each}
          {#if stream.tags.length > 3}<span class="more" title={stream.tags.slice(3).join(', ')}>+{stream.tags.length - 3}</span>{/if}
        </div>
      {/if}
    </div>
  </div>
</div>

<style>
  .card {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  .pic {
    position: relative;
    aspect-ratio: 16 / 9;
    padding: 0;
    background: var(--surface);
    border: 0;
    border-radius: var(--r-surface);
    overflow: hidden;
  }
  /* V118-83 Picked is a fill: the picture steps back behind the accent tint. */
  .queued {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    padding: 8px;
    background: var(--accent-dim);
    color: var(--text);
    animation: queued var(--fast) ease-out;
  }
  @keyframes queued {
    from {
      opacity: 0;
    }
  }
  .queued-name {
    max-width: 100%;
    overflow: hidden;
    font-size: 0.95rem;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .queued-word {
    font-size: 0.8rem;
  }
  .queued-undo {
    display: flex;
    align-items: center;
    gap: 5px;
    margin-top: 4px;
    padding: 3px 8px;
    background: var(--elevated);
    border-radius: var(--r-control);
    font-size: 0.8rem;
    font-weight: 600;
  }
  .pic:hover .queued-undo {
    background: var(--surface-hover);
  }
  .picked img {
    opacity: 0.18;
  }
  .picked .tag {
    opacity: 0;
  }
  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    transition:
      transform var(--base) var(--ease),
      opacity var(--fast);
  }
  .card:not(.picked) .pic:hover img {
    transform: scale(1.03);
  }
  .tag {
    position: absolute;
    padding: 0 5px;
    background: var(--scrim-strong);
    border-radius: var(--r-inner-3);
    color: var(--on-video);
    font-size: 0.72rem;
    font-variant-numeric: tabular-nums;
    transition: opacity var(--fast);
  }
  /* V114-28 Top left: a Rerun mark and the Mature chip side by side. */
  .badges {
    position: absolute;
    top: 6px;
    left: 6px;
    display: flex;
    gap: 4px;
  }
  .badges .tag {
    position: static;
  }
  .rerun {
    background: #9a6a00;
    font-weight: 700;
  }
  .viewers {
    bottom: 6px;
    left: 6px;
  }
  .uptime {
    bottom: 6px;
    right: 6px;
  }
  .quick {
    position: absolute;
    top: 6px;
    right: 6px;
    opacity: 0;
    transition: opacity var(--fast);
  }
  .card:hover .quick,
  .quick:focus-within {
    opacity: 1;
  }
  .info {
    display: flex;
    gap: 10px;
    min-width: 0;
  }
  .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  /* V108-F59e An unbreakable name ends in an ellipsis instead of pushing the card wider. */
  .name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
    font-size: 0.85rem;
  }
  .title {
    font-size: 0.8rem;
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .game {
    align-self: flex-start;
    max-width: 100%;
    font-size: 0.78rem;
    color: var(--dim);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .link {
    padding: 0;
    background: none;
    border: 0;
    text-align: left;
  }
  .link:hover {
    color: var(--accent-text);
  }
  .tags {
    display: flex;
    gap: 4px;
    margin-top: 2px;
    overflow: hidden;
  }
  .chip {
    flex: 0 1 auto;
    min-width: 3em;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    padding: 0 7px;
    /* V110-A16 Keep the tag height stable in both looks. */
    height: 24px;
    line-height: 22px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--r-chip);
    color: var(--muted);
    font-size: 0.72rem;
  }
  .more {
    flex: none;
    align-self: center;
    color: var(--muted);
    font-size: 0.72rem;
  }
  .chip:hover {
    background: var(--surface-hover);
    color: var(--text);
  }
</style>
