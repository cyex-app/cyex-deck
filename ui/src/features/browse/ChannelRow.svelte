<!-- A channel as a list row (1.6): live ones with category, title and viewers, offline
     ones with when they were last live (H1). Hovering a live one peeks at it. -->
<script lang="ts">
  import EmojiText from '../../components/EmojiText.svelte';
  import Avatar from '../../components/Avatar.svelte';
  import { openMenu } from '../../components/menu.svelte';
  import type { ChannelCard } from '../../ipc/bindings/ChannelCard';
  import { nowMinute } from '../../lib/clock.svelte';
  import { formatDate, formatNumber } from '../../lib/format';
  import { cardClick, cardMenu } from './cardMenu';
  import { uptime } from '../player/time';
  import { since } from './lists';
  import { type Nav, picked, PICKED_WORD } from './open.svelte';
  import { peekAt, unpeek, unpeekFrom } from './peeking.svelte';
  import QuickOpen from './QuickOpen.svelte';
  import { keys, warm } from './quickKeys.svelte';
  import { tooltip } from '../../components/tooltip.svelte';
  import { whoName, whoText } from '../../lib/who.svelte';

  /** V108-N03 "next: 2026/10/30 20:00", when the channel has a stream planned. */
  let { card, nav, next = '' }: { card: ChannelCard; nav: Nav; next?: string } = $props();

  const click = $derived(cardClick(nav, card));
  const isPicked = $derived(picked.has(card.id));
  const stream = $derived(card.stream);
  const last = $derived(since(card.lastLive, nowMinute()));
  // "Live 2 days ago · Just Chatting · title"; the full title rides in the tooltip.
  const offline = $derived([last ? `Live ${last}` : '', next, card.lastGame, card.lastTitle].filter(Boolean).join(' · '));
  const ownPeek = (node: HTMLElement) => ({ destroy: () => unpeekFrom(node) });
  // V115-H2 The quick buttons are built on first hover or focus (or while the keyboard is in use).
  let hot = $state(false);
  const offlineTip = $derived([card.lastLive ? formatDate(new Date(card.lastLive)) : '', next, card.lastGame, card.lastTitle].filter(Boolean).join(' · '));
</script>

<div class="row" class:picked={isPicked} use:warm={() => (hot = true)}>
  <button
    use:ownPeek
    class="main"
    aria-label={isPicked ? `Remove ${whoText(card.login, card.name)} from multi-view` : picked.selecting ? `Add ${whoText(card.login, card.name)} to multi-view` : undefined}
    class:live={!!stream}
    onclick={(e) => (unpeek(), click.onclick(e))}
    onauxclick={click.onauxclick}
    onmousedown={click.onmousedown}
    onmouseenter={(e) => stream && peekAt(e.currentTarget, card)}
    onmouseleave={unpeek}
    oncontextmenu={(e) => (e.preventDefault(), unpeek(), openMenu(e, cardMenu(nav, card)))}
  >
    <span class="av">
      <Avatar src={card.avatar} name={card.name} size={26} />
      {#if stream}<span class="dot" class:rerun={stream.rerun}></span>{/if}
    </span>
    <span class="name">{whoName(card.login, card.name)}</span>
    {#if stream}
      <span class="game">{stream.game?.name ?? ''}</span>
      <span class="title" class:word={isPicked}>{#if isPicked}{PICKED_WORD}{:else}<EmojiText text={stream.title} />{/if}</span>
      <span class="num">{formatNumber(stream.viewers)}</span>
      <span class="num dim">{uptime(stream.startedAt, nowMinute())}</span>
    {:else if isPicked}
      <span class="title word">{PICKED_WORD}</span>
    {:else}
      <span class="title dim" use:tooltip={{ label: offlineTip, when: () => !!offlineTip }}>{offline}</span>
    {/if}
  </button>
  <div class="quick">{#if (hot || keys.on) && !isPicked && !picked.selecting}<QuickOpen channel={card} {nav} flat />{/if}</div>
</div>

<style>
  .row {
    position: relative;
    display: flex;
    align-items: center;
    border-radius: var(--r-inner-3);
    transition: background var(--fast);
  }
  .row:hover {
    background: var(--row-hover);
  }
  /* V118-83 Picked stays filled under the pointer; the rest steps back. */
  .row.picked {
    background: var(--accent-dim);
  }
  .picked :global(.avatar) {
    opacity: 0.4;
  }
  .main {
    flex: 1;
    min-width: 0;
    display: grid;
    grid-template-columns: 30px minmax(90px, 170px) 1fr;
    align-items: center;
    gap: 10px;
    height: 36px;
    padding: 0 8px;
    background: none;
    border: 0;
    color: var(--text);
    text-align: left;
  }
  .main:not(.live) {
    grid-template-columns: 30px max-content 1fr;
  }
  .main.live {
    grid-template-columns: 30px minmax(90px, 170px) minmax(60px, 160px) 1fr 64px 64px;
  }
  .av {
    position: relative;
    display: flex;
  }
  .dot {
    position: absolute;
    right: -1px;
    bottom: -1px;
    width: 9px;
    height: 9px;
    background: var(--live);
    border: 2px solid var(--bg);
    border-radius: 50%;
  }
  .dot.rerun {
    background: var(--yellow);
  }
  .name {
    font-weight: 600;
    font-size: 0.85rem;
  }
  .name,
  .game,
  .title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .game,
  .title {
    font-size: 0.8rem;
    color: var(--muted);
  }
  .title.word {
    color: var(--accent-text);
    font-weight: 600;
  }
  .picked .dim {
    color: var(--muted);
  }
  .num {
    text-align: right;
    font-size: 0.8rem;
    font-variant-numeric: tabular-nums;
  }
  .dim {
    color: var(--dim);
  }
  .quick {
    position: absolute;
    right: 4px;
    padding-left: 12px;
    background: linear-gradient(to right, transparent, var(--bg) 12px);
    opacity: 0;
    pointer-events: none;
  }
  .row:hover .quick,
  .quick:focus-within {
    opacity: 1;
    pointer-events: auto;
  }
  :global([data-corners='rounded']) .row {
    margin-inline: 4px;
  }
  :global([data-corners='rounded']) .main {
    padding-inline: 4px;
    border-radius: var(--r-inner);
  }
</style>
