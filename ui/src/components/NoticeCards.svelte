<script lang="ts">
  import { untrack } from 'svelte';
  import { flip } from 'svelte/animate';
  import { fly } from 'svelte/transition';
  import { BASE, FAST, reduced } from '../lib/motion';
  import { frosted } from '../design/glass';
  import { CARD_MS, cards } from '../lib/noticeCards.svelte';
  import { streamer } from '../lib/streamer.svelte';
  import { notifyEvents } from '../ipc/notify';
  import { tabs, tiles } from '../features/tabs/tabs.svelte';
  import Avatar from './Avatar.svelte';
  import Button from './Button.svelte';
  import { type CardAction, cardAction } from './noticeActions';
  import Icon from './Icon.svelte';

  // V108-C37 Listens here, so the main window draws them and nothing else does.
  $effect(() => {
    const off = notifyEvents.onCard((c) => cards.push(c));
    return () => void off.then((f) => f());
  });

  // V108-C37e Streamer mode coming on takes the cards already up off the screen too.
  $effect(() => {
    if (streamer.hides('noNotifications')) untrack(() => cards.items.map((c) => c.id)).forEach((id) => cards.dismiss(id));
  });

  // V108-C39 Read at draw time, so the button is right if a tab opened or closed meanwhile.
  const tabRefs = $derived(tabs.list.map((t) => ({ id: t.id, logins: tiles(t).map((x) => x.channel.login) })));

  function press(id: number, a: CardAction) {
    cards.dismiss(id);
    if (a.raise) void notifyEvents.focusMain();
    void notifyEvents.open(a.open);
  }

  // V108-F57i A card closed by Escape or its x hands the focus on: the next card's body, else where it came from.
  let stack = $state<HTMLElement>();
  let cameFrom: HTMLElement | null = null;
  function enter(e: FocusEvent) {
    const from = e.relatedTarget;
    if (from instanceof HTMLElement && !stack?.contains(from)) cameFrom = from;
  }
  function close(id: number, card: HTMLElement) {
    const had = card.contains(document.activeElement);
    const all = [...(stack?.querySelectorAll<HTMLElement>('.card') ?? [])];
    const at = all.indexOf(card);
    const near = all[at + 1] ?? all[at - 1];
    const back = cameFrom;
    // V108-F59b The card stays in the DOM while it fades out, so the target is chosen and focused before it goes.
    if (had) (near?.isConnected ? near.querySelector<HTMLElement>('.body') : back?.isConnected ? back : null)?.focus();
    cards.dismiss(id);
  }

  function act(id: number) {
    const c = cards.items.find((x) => x.id === id);
    cards.dismiss(id);
    if (c) void notifyEvents.open(c.open);
  }

  /** V119-30 A glass card that fades is cut off from what's behind it: it slides in from the edge instead. */
  const from = (x: number) => (document.documentElement.dataset.panes ? { x: 344, opacity: 1 } : { x });
</script>

<!-- Top right under the title bar, so the window buttons stay clear. Newest on top. Hover or
     focus holds a card; C37d it lets go only when neither the pointer nor focus is on it. Separate from the centre toasts. -->
<div class="stack" role="region" aria-label="Notifications" bind:this={stack}>
  {#each cards.items as c (c.id)}
    {@const a = cardAction(c.kind, c.open, tabRefs)}
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions (hover and focus hold it; Escape from its buttons closes it) -->
    <div
      class="card {c.kind}"
      data-frost
      use:frosted
      role="status"
      animate:flip={{ duration: reduced() ? 0 : BASE }}
      in:fly={{ ...from(16), duration: reduced() ? 0 : BASE }}
      out:fly={{ ...from(12), duration: reduced() ? 0 : FAST }}
      onmouseenter={() => cards.hold(c.id)}
      onmouseleave={(e) => !e.currentTarget.contains(document.activeElement) && cards.release(c.id)}
      onfocusin={(e) => (cards.hold(c.id), enter(e))}
      onfocusout={(e) => !e.currentTarget.matches(':hover') && !e.currentTarget.contains(e.relatedTarget as Node | null) && cards.release(c.id)}
      onkeydown={(e) => e.key === 'Escape' && close(c.id, e.currentTarget)}
    >
      <button class="body" title={c.text || undefined} onclick={() => act(c.id)}>
        <Avatar src={c.image} name={c.title} size={32} />
        <span class="words">
          <span class="title">{c.title}</span>
          <!-- V108-C37e One line each: the go-live message (or title), then the game. -->
          {#each c.text.split('\n').filter(Boolean).slice(0, 2) as line, i (i)}<span class="text">{line}</span>{/each}
        </span>
      </button>
      <button class="x" aria-label="Close" onclick={(e) => close(c.id, e.currentTarget.closest('.card') as HTMLElement)}><Icon name="x" size={10} /></button>
      <!-- V114-55 How long the card stays; it waits with the card while hovered or focused. -->
      {#if !reduced()}
        <span class="edge" aria-hidden="true"><span class="left" style:animation-duration="{CARD_MS}ms" style:--steps={CARD_MS * 0.06}></span></span>
      {/if}
      {#if a}
        <div class="actions"><Button small onclick={() => press(c.id, a)}>{a.label}</Button></div>
      {/if}
    </div>
  {/each}
</div>

<style>
  .stack {
    position: fixed;
    top: calc(var(--chrome-h) + 10px);
    right: 12px;
    width: min(320px, calc(100vw - 24px));
    display: flex;
    flex-direction: column;
    gap: 8px;
    pointer-events: none;
    z-index: var(--z-toast);
  }
  .card {
    position: relative;
    display: flex;
    flex-direction: column;
    /* V110-A9 Solid; V119-30 frosted glass when that's on. */
    background: var(--elevated);
    border: 1px solid var(--border-strong);
    border-radius: var(--r-surface);
    box-shadow: var(--shadow-pop);
    font-size: 0.85rem;
    pointer-events: auto;
  }
  .body {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 9px 26px 9px 10px;
    background: none;
    border: 0;
    border-radius: calc(var(--r-surface) - 1px);
    text-align: left;
  }
  .body:hover {
    background: var(--surface-hover);
  }
  .words {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .title {
    font-weight: 600;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .text {
    color: var(--muted);
    font-size: 0.8rem;
    /* One short line; the title or game under it is cut at the card's edge. */
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  /* V108-C39 Under the text, level with it; a sibling of the body so a press never opens the card. */
  .actions {
    display: flex;
    padding: 0 10px 9px 52px;
  }
  /* V119-32 The bar ends where the card's corners do. Not on the card itself: it would cut the focus ring. */
  .edge {
    position: absolute;
    inset: 0;
    overflow: hidden;
    border-radius: calc(var(--r-surface) - 1px);
    pointer-events: none;
  }
  .left {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 2px;
    background: color-mix(in srgb, var(--text) 45%, transparent);
    transform-origin: left;
    /* V118-P5 60 steps a second, not one per frame of a faster screen. */
    animation: drain steps(var(--steps)) forwards;
  }
  .card:hover .left,
  .card:focus-within .left {
    animation-play-state: paused;
  }
  @keyframes drain {
    to {
      transform: scaleX(0);
    }
  }
  .x {
    position: absolute;
    top: 4px;
    right: 4px;
    width: 18px;
    height: 18px;
    display: grid;
    place-items: center;
    padding: 0;
    background: none;
    border: 0;
    border-radius: var(--r-inner);
    color: var(--muted);
  }
  /* V108-F57i A 24 px hit area around the 18 px box; the look stays. */
  .x::before {
    content: '';
    position: absolute;
    inset: -3px;
  }
  .x:hover {
    background: var(--surface-hover);
    color: inherit;
  }
</style>
