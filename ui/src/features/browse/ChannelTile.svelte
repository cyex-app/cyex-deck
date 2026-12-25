<!-- An offline channel in home's grid (1.6): picture, name, when it was last live (H1). -->
<script lang="ts">
  import Avatar from '../../components/Avatar.svelte';
  import { openMenu } from '../../components/menu.svelte';
  import type { ChannelCard } from '../../ipc/bindings/ChannelCard';
  import { nowMinute } from '../../lib/clock.svelte';
  import { formatDate } from '../../lib/format';
  import { cardClick, cardMenu } from './cardMenu';
  import { since } from './lists';
  import { type Nav, picked, PICKED_WORD } from './open.svelte';
  import QuickOpen from './QuickOpen.svelte';
  import { keys, warm } from './quickKeys.svelte';
  import { tooltip } from '../../components/tooltip.svelte';
  import { whoName, whoText } from '../../lib/who.svelte';

  /** V108-N03 "next: 2026/10/30 20:00", when the channel has a stream planned. */
  let { card, nav, next = '' }: { card: ChannelCard; nav: Nav; next?: string } = $props();

  const click = $derived(cardClick(nav, card));
  const isPicked = $derived(picked.has(card.id));
  const last = $derived(since(card.lastLive, nowMinute()));
  const sub = $derived([card.lastGame, card.lastTitle].filter(Boolean).join(' · '));
  // V115-H2 The quick buttons are built on first hover or focus (or while the keyboard is in use).
  let hot = $state(false);
</script>

<div class="tile" class:picked={isPicked} use:warm={() => (hot = true)}>
  <button
    class="body"
    aria-label={isPicked ? `Remove ${whoText(card.login, card.name)} from multi-view` : picked.selecting ? `Add ${whoText(card.login, card.name)} to multi-view` : undefined}
    onclick={click.onclick}
    onauxclick={click.onauxclick}
    onmousedown={click.onmousedown}
    oncontextmenu={(e) => (e.preventDefault(), openMenu(e, cardMenu(nav, card)))}
  >
    <Avatar src={card.avatar} name={card.name} size={52} />
    <span class="name" title={whoText(card.login, card.name)}>{whoName(card.login, card.name)}</span>
    {#if isPicked}<span class="word">{PICKED_WORD}</span>{:else}<span class="last" use:tooltip={{ label: card.lastLive ? formatDate(new Date(card.lastLive)) : '', when: () => !!card.lastLive }}>
      {last ? `Live ${last}` : 'Not live lately'}
    </span>{/if}
    {#if sub}<span class="sub" use:tooltip={{ label: sub }}>{sub}</span>{/if}
    {#if next}<span class="next">{next}</span>{/if}
  </button>
  <div class="quick">{#if (hot || keys.on) && !isPicked && !picked.selecting}<QuickOpen channel={card} {nav} flat />{/if}</div>
</div>

<style>
  .tile {
    position: relative;
    display: flex;
    flex-direction: column;
    min-width: 0;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--r-surface);
    transition: background var(--fast);
  }
  .tile:hover {
    background: var(--surface-hover);
  }
  /* V118-83 Picked is a fill, the rest steps back. */
  .tile.picked {
    background: var(--accent-dim);
  }
  .picked :global(.avatar) {
    opacity: 0.4;
  }
  .word {
    color: var(--accent-text);
    font-size: 0.75rem;
    font-weight: 600;
  }
  .picked .sub,
  .picked .next {
    color: var(--muted);
  }
  .body {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    padding: 14px 8px 36px;
    background: none;
    border: 0;
    color: var(--text);
    min-width: 0;
  }
  .name {
    min-width: 0;
    max-width: 100%;
    margin-top: 4px;
    font-weight: 600;
    font-size: 0.85rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .last {
    color: var(--dim);
    font-size: 0.75rem;
  }
  .sub {
    max-width: 100%;
    color: var(--dim);
    font-size: 0.7rem;
    /* V108-F59l No opacity: --dim already sits at 4.5:1 and 80 % of it fell to 3.4 (light). */
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .next {
    color: var(--muted);
    font-size: 0.72rem;
    font-variant-numeric: tabular-nums;
  }
  .quick {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 4px;
    display: flex;
    justify-content: center;
    opacity: 0;
    transition: opacity var(--fast);
  }
  .tile:hover .quick,
  .quick:focus-within {
    opacity: 1;
  }
</style>
