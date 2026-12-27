<!-- 1.9 The channel's pinned message, above the chat. Can be folded to one line, hidden
     into the events button while it's pinned (V103-04) or closed until the pin changes;
     mods can take it down (V101-34) or delete the message (V107), from its ⋮ menu (V107-P4). It always starts open, with who sent and who pinned
     it, both names open their usercard (V107-P5); folding is for this pin only (V106-19). A pin that ends shows a timer bar. Its text is semibold and a step larger than chat
     (Settings → General, V105-03), so it reads at a glance. In a short chat it folds to one
     line by itself, so chat lines stay in view (V107-R3). V110-U43 While a raid banner shows it
     folds to one line, and opens again after unless it was folded by hand; hidden or closed
     stays so. -->
<script lang="ts">
  import { untrack } from 'svelte';

  import Icon from '../../components/Icon.svelte';
  import { everyShown } from '../../lib/awake';
  import { barSteps } from '../../lib/barSteps';
  import { openMenuAt, type MenuEntry } from '../../components/menu.svelte';
  import type { Pinned } from '../../ipc/bindings/Pinned';
  import { chatIpc } from '../../ipc/chat';
  import { emotesIpc } from '../../ipc/emotes';
  import { cyextvOn } from '../../lib/cyextv';
  import { looks } from '../emotes/looks.svelte';
  import { wornFont } from '../emotes/nameFont';
  import { wornPaint } from '../emotes/wornPaint';
  import { hideTip, showTip, tooltip } from '../../components/tooltip.svelte';
  import { systemIpc } from '../../ipc/system';
  import { errorText } from '../../lib/errors';
  import { bannerIn, reduced } from '../../lib/motion';
  import { toast } from '../../lib/toast.svelte';
  import { settings } from '../../lib/settings.svelte';
  import EmoteCard from '../emotes/EmoteCard.svelte';
  import { emojiName } from '../emotes/emoji';
  import type { CardTarget } from '../emotes/emotes';
  import Body from './Body.svelte';
  import { cardOf } from './cardData';
  import { pinKey, pinLive, shows } from './eventStrip';
  import { eventStrip } from './eventStrip.svelte';
  import { shownName } from './names';
  import { ownNameColor } from './ownColor';
  import { pinSent } from './pinTime';
  import { formatStamp } from '../../lib/format';
  import { nowSecond } from '../../lib/clock.svelte';
  import { pinLeft, pinSpan } from './pinTimer';
  import { lineStacks } from './stacked';
  import { handFold, newPin, PIN_OPEN, raidFold, raidSlim, type PinFold } from './raidBanner';

  interface Props {
    pin: Pinned;
    channel: string;
    /** V106-31/32 The account reading the chat, for the emote card's 7TV edits. */
    account?: string | null;
    /** Only for mods (1.57). */
    onunpin?: () => void;
    /** V107 Deletes the pinned message; only for mods. */
    ondelete?: () => void;
    /** V107 Why Delete is greyed out (Twitch's rules), or null. */
    deleteWhy?: string | null;
    /** V110-U43 A raid banner shows above: folded to one line until it goes. */
    raiding?: boolean;
  }

  let { pin, channel, account = null, onunpin, ondelete, deleteWhy = null, raiding = false }: Props = $props();

  /** V106-19 Open on every new pin; clicking folds it to two lines (one while the chat is
   * short, A13). Never saved. */
  let fold = $state<PinFold>(PIN_OPEN);
  const open = $derived(fold.open);
  /** V110-U43 Folds for a raid and back after it, the way it was before. */
  $effect(() => {
    const r = raiding;
    untrack(() => (fold = raidFold(fold, r)));
  });
  const slim = $derived(raidSlim(fold));
  let el = $state<HTMLElement>();
  let short = $state(false);
  let textEl = $state<HTMLElement>();
  /** V107-R3 A short chat folds the pin by itself to one line; a click there unfolds it
   * for now. Room again: back to `open`, and the next squeeze folds it again. */
  let handOpen = $state(false);
  const shown = $derived(short ? handOpen : open);
  function toggle() {
    if (short) handOpen = !handOpen;
    else fold = handFold(fold);
  }

  /** A13 Under this the chat has little room for messages, so the banner takes one line. */
  const SHORT_PX = 300;
  /** V107-R3b Whatever the chat's size: a banner whose full text would take over 40 % of the
   * chat's height folds too (a ~130 px column). The estimate is the same folded or not
   * (full text height + fixed head and padding), so it can't flip back and forth. */
  const TALL_SHARE = 0.4;
  const CHROME_PX = 40;
  function tooTall(host: HTMLElement) {
    return (textEl?.scrollHeight ?? 0) + CHROME_PX > host.clientHeight * TALL_SHARE;
  }
  $effect(() => {
    const host = el?.closest<HTMLElement>('.chat') ?? el?.parentElement;
    if (!host) return;
    const ro = new ResizeObserver(() => {
      const next = host.clientHeight < SHORT_PX || tooTall(host);
      if (next !== short) handOpen = false;
      short = next;
    });
    ro.observe(host);
    ro.observe(el!);
    return () => ro.disconnect();
  });

  // V106-19 A kept-mounted tab that shows again (display:none before) opens it again.
  $effect(() => {
    if (!el || typeof IntersectionObserver !== 'function') return;
    let was = false;
    const io = new IntersectionObserver(([entry]) => {
      if (entry.isIntersecting && !was) untrack(() => (fold = newPin(raiding)));
      was = entry.isIntersecting;
    });
    io.observe(el);
    return () => io.disconnect();
  });

  const key = $derived(pinKey(pin.id));
  $effect(() => {
    key;
    untrack(() => (fold = newPin(raiding)));
    handOpen = false;
  });

  /** V106-19 Twitch's startsAt when it has one, else when this banner first saw the pin. */
  let seen = { id: '', at: 0 };
  function seenAt(id: string) {
    if (seen.id !== id) seen = { id, at: Date.now() };
    return seen.at;
  }
  // s1-1 Reduce motion can flip while a pin shows: the bar and its tick follow at once.
  let still = $state(reduced());
  $effect(() => {
    if (typeof matchMedia !== 'function') return;
    const q = matchMedia('(prefers-reduced-motion: reduce)');
    const flip = () => (still = q.matches);
    q.addEventListener('change', flip);
    return () => q.removeEventListener('change', flip);
  });
  let tick = $state(Date.now());
  $effect(() => {
    if (!still || !pin.endsAt) return;
    tick = Date.now();
    return everyShown(() => (tick = Date.now()), 10_000);
  });
  const span = $derived(pinSpan(pin, seenAt(pin.id), still ? tick : Date.now()));
  /** V107 The time left, beside who pinned it; ticks on the shared 1 s clock. */
  const left = $derived.by(() => {
    const end = pin.endsAt ? Date.parse(pin.endsAt) : NaN;
    return Number.isNaN(end) ? null : pinLeft(end - nowSecond());
  });

  /** V108 The bar runs as a Web Animation started a frame after it mounts, not a CSS one: a
   * keyframe animation on a node inserted together with the banner could stay unpainted until
   * something else (folding) repainted the banner. Reruns when the span changes. */
  function run(node: HTMLElement, p: { from: number; ms: number; still: boolean }) {
    let anim: Animation | undefined;
    let raf = 0;
    const start = (q: typeof p) => {
      anim?.cancel();
      cancelAnimationFrame(raf);
      node.style.transform = `scaleX(${q.from})`;
      if (q.still || typeof node.animate !== 'function') return;
      raf = requestAnimationFrame(() => {
        anim = node.animate([{ transform: `scaleX(${q.from})` }, { transform: 'scaleX(0)' }], {
          duration: q.ms,
          easing: barSteps(node, q.ms),
          fill: 'forwards',
        });
      });
    };
    start(p);
    return {
      update: start,
      destroy() {
        cancelAnimationFrame(raf);
        anim?.cancel();
      },
    };
  }

  /** V107-P4 Mods: Unpin, Delete; everyone: Hide for yourself (paid pins have no mod items).
   * s3-1 Unpin and Delete act for everyone, so they ask once more over their own item, with
   * the menu still open, for 3 s (V107-P5). */
  function menuItems(): MenuEntry[] {
    return [
      ...(onunpin
        ? [{ label: 'Unpin', icon: 'pinOff', note: 'Takes it down for everyone.', confirm: 'Click to unpin', run: () => onunpin?.() } as const]
        : []),
      ...(ondelete
        ? [
            {
              label: 'Delete message',
              icon: 'trash',
              danger: true,
              disabled: !!deleteWhy,
              note: deleteWhy ?? 'Removes it from chat and unpins it.',
              confirm: 'Click to delete',
              run: () => ondelete?.(),
            } as const,
          ]
        : []),
      'separator',
      {
        label: 'Hide for yourself',
        icon: 'eyeOff',
        note: 'Only for you, until the next pin.',
        run: () => eventStrip.close(channel, key),
      },
    ];
  }

  /** 1.41 The emote card opened from the pin, like from a chat line. */
  let card = $state<CardTarget | null>(null);

  /** c-9 A link in the text opens, an emote opens its card; the rest of the text folds. */
  function textClick(e: MouseEvent) {
    const emote = (e.target as HTMLElement).closest<HTMLElement>('[data-emote]');
    if (emote) {
      e.stopPropagation();
      hideTip();
      const d = cardOf(emote);
      if (!d) return;
      const sender = pin.message.sender?.id;
      card = { ...d, ...(sender && { sender }), rect: emote.getBoundingClientRect() };
      return;
    }
    const a = (e.target as HTMLElement).closest<HTMLElement>('[data-link]');
    if (a) {
      e.preventDefault();
      e.stopPropagation();
      hideTip();
      systemIpc.openChatLink(a.dataset.link!).catch((err) => toast.error(errorText(err)));
      return;
    }
    toggle();
  }

  function textKey(e: KeyboardEvent) {
    if (e.target !== e.currentTarget || (e.key !== 'Enter' && e.key !== ' ')) return;
    e.preventDefault();
    toggle();
  }

  /** The same tips as chat lines: links, emotes, badges, emoji. */
  const TIPS = '[data-tip],[data-link],[data-emoji]';

  function textOver(e: MouseEvent) {
    const a = (e.target as HTMLElement).closest<HTMLElement>(TIPS);
    if (!a) return;
    if (a.dataset.link) {
      if (a.dataset.host) showTip(a, { label: `Opens ${a.dataset.host}` });
    } else if (a.dataset.emoji) {
      emojiName(a.dataset.emoji)
        .then((name) => name && a.matches(':hover') && showTip(a, { label: name }))
        .catch(() => {});
    } else showTip(a, { label: a.dataset.tip ?? '', hint: a.dataset.hint, image: a.dataset.tipImg });
  }

  function textOut(e: MouseEvent) {
    const a = (e.target as HTMLElement).closest(TIPS);
    if (a && !a.contains(e.relatedTarget as Node)) hideTip();
  }
  const c = $derived(settings.v.chat);
  const sender = $derived(pin.message.sender);
  const name = $derived(sender ? shownName(sender, c.names, c.users[sender.id]) : null);
  // V108-N08
  /** V110-B5 When the pinned message was sent. */
  const sentAt = $derived(pinSent(pin.message.ts));
  const nameColor = $derived(sender ? (ownNameColor(c.users[sender.id]?.color) ?? sender.color) : null);
  // V117-33 The sender's 7TV or cyex.tv paint, as on their chat line. A pin can be older than the
  // chat open here, so 7TV may not have sent their look: it is asked for, as a usercard does.
  $effect(() => {
    const id = sender?.id;
    if (id && (c.paints.seventv || cyextvOn(c.cyextvCosmetics || c.cyextvFonts))) void emotesIpc.cardLook(id).catch(() => {});
  });
  const worn = $derived(sender ? looks.look(sender.id) : null);
  const paintId = $derived(wornPaint(worn, c));
  const paint = $derived(looks.paintClass(paintId));
  const paintName = $derived(paint ? looks.paintName(paintId) : null);
  const font = $derived(name ? looks.fontFamily(wornFont(worn, name.name, c)) : null);
  /** V107-P5 Who pinned it, for their usercard; older reads had only the display name. */
  const byLogin = $derived(pin.byLogin ?? (pin.by && /^\w+$/.test(pin.by) ? pin.by.toLowerCase() : null));

  /** V107-P5 A name opens its usercard, like a name in chat. */
  function usercard(login: string) {
    hideTip();
    chatIpc.openUsercard(channel, login).catch((err) => toast.error(errorText(err)));
  }
  function cardKey(e: KeyboardEvent, login: string) {
    if (e.key !== 'Enter' && e.key !== ' ') return;
    e.preventDefault();
    usercard(login);
  }
</script>

{#if shows(eventStrip.of(channel), key)}
  <div class="pin" in:bannerIn class:paid={pin.paid} class:open={shown} class:short class:slim bind:this={el}>
    <Icon name="pin" size={14} />
    <div class="main">
      <!-- V107-R3 Folded in a short chat: the text's one line only. -->
      {#if ((sender && name) || pin.by || left) && (shown || !short) && !slim}
        <div class="head">
          <span class="who">
            {#if sentAt}<time class="sent" datetime={new Date(pin.message.ts).toISOString()} data-tip="Sent {formatStamp(pin.message.ts)}">{sentAt}</time>{/if}
            {#if sender && name}
              <span
                class="name {paint ?? ''}"
                class:painted={!!paint}
                class:fonted={!!font}
                style:--nf={font}
                data-tip={paintName}
                data-tip-paint={paintName ? paint : null}
                role="link"
                tabindex="0"
                aria-label="{name.name}, open usercard"
                style="--cd:{nameColor?.dark};--cl:{nameColor?.light}"
                onclick={() => usercard(sender.login)}
                onkeydown={(e) => cardKey(e, sender.login)}>{name.name}</span
              >
            {/if}
            {#if pin.by}<span class="by"
                >{sender && name ? '· ' : ''}Pinned by {#if byLogin}<span
                    class="pinner"
                    role="link"
                    tabindex="0"
                    aria-label="{pin.by}, open usercard"
                    onclick={() => usercard(byLogin)}
                    onkeydown={(e) => cardKey(e, byLogin)}>{pin.by}</span
                  >{:else}{pin.by}{/if}</span
              >{/if}
          </span>
          {#if left}<span class="left" aria-label="{left} left">{left}</span>{/if}
        </div>
      {/if}
      <!-- c-9 Not a button: its links stay links. The link tips are extra, like in chat. -->
      <!-- svelte-ignore a11y_mouse_events_have_key_events -->
      <div
        class="text"
        class:stacked={lineStacks(pin.message.body)}
        bind:this={textEl}
        role="button"
        tabindex="0"
        aria-expanded={shown}
        onclick={textClick}
        onkeydown={textKey}
        onmouseover={textOver}
        onmouseout={textOut}
        onblur={hideTip}
      >
        <Body fragments={pin.message.body} {channel} />
      </div>
    </div>
    <!-- V107-P4 Two controls: ⋮ (Unpin, Delete, Hide for yourself), then the chevron. -->
    <button
      class="close"
      aria-label="Pinned message options"
      aria-haspopup="menu"
      use:tooltip={{ label: 'More' }}
      onclick={(e) => {
        hideTip();
        openMenuAt(e, menuItems());
      }}
    >
      <Icon name="moreV" size={13} />
    </button>
    {#if pinLive(pin, Date.now())}
      <button
        class="close"
        aria-label="Hide pinned message"
        use:tooltip={{ label: 'Hide', hint: 'Tucks it into the events button.' }}
        onclick={() => eventStrip.hide(channel, { key, live: true })}
      >
        <Icon name="chevronUp" size={13} />
      </button>
    {/if}
    {#if span}
      {#key pin.id}
        <div
          class="timer"
          use:run={{ from: span.frac, ms: Math.round(span.left), still }}
          aria-hidden="true"
        ></div>
      {/key}
    {/if}
  </div>
{/if}
{#if card}
  {#key card}<EmoteCard target={card} login={channel} {account} onclose={() => (card = null)} />{/key}
{/if}

<style>
  .pin {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    margin: 6px 8px 2px;
    padding: 7px 8px 7px 10px;
    background: var(--surface);
    border: 1px solid var(--border-strong);
    border-radius: var(--r-surface);
    color: var(--muted);
    position: relative;
    overflow: hidden;
  }
  .main {
    flex: 1;
    min-width: 0;
  }
  .head {
    margin-bottom: 2px;
    font-size: calc(var(--chat-size) * 0.9);
    line-height: calc(1.3 + var(--lh-add));
    display: flex;
    align-items: baseline;
    gap: 8px;
  }
  .who {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  /* V118-97 A name font's tails reach past the line: cut a little further out. */
  .who:has(:global(.fonted)) {
    padding-block: 0.4em;
    margin-block: -0.4em;
  }
  /* V107 The countdown: small, steady digits, quiet like the rest of the head. */
  .left {
    flex: none;
    color: var(--dim);
    font-size: var(--text-hint);
    font-variant-numeric: tabular-nums;
  }
  /* V106-19 Shrinks to the pin's end on the compositor; no per-frame script (run, above). */
  .timer {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 2px;
    /* s2-5 Readable on either theme, whatever the accent. */
    background: var(--accent-text);
    opacity: 0.7;
    transform-origin: left center;
    will-change: transform;
  }
  .pin.paid {
    border-color: var(--twitch);
  }
  .pin > :global(svg) {
    flex: none;
    margin-top: 2px;
  }
  .text {
    display: block;
    width: 100%;
    padding: 0;
    background: none;
    border: 0;
    color: var(--text);
    text-align: left;
    cursor: default;
    /* V105-03 Tight lines; a line with an emote grows to fit it (below). */
    font: 400 calc(var(--chat-size) + var(--pinned-step)) / 1.3 var(--chat-font);
    overflow-wrap: anywhere;
  }
  /* V107-Mj Zalgo stays inside the banner (Line.svelte). */
  .text.stacked {
    overflow-y: clip;
  }
  .text :global(.emote),
  .text :global(.stack) {
    margin: 0;
    vertical-align: middle;
  }
  .pin:not(.open) .text {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
  }
  .pin.short:not(.open) .text,
  .pin.slim:not(.open) .text {
    -webkit-line-clamp: 1;
    line-clamp: 1;
  }
  .name {
    color: color-mix(in srgb, var(--cd) var(--name-own), var(--text));
    font-weight: 700;
  }
  :global(:root[data-theme='light']) .name {
    color: color-mix(in srgb, var(--cl) var(--name-own), var(--text));
  }
  /* V110-B5 Like a chat line's time. */
  .sent {
    margin-right: 6px;
    color: var(--dim);
    font: 600 0.72rem var(--font-mono);
    font-variant-numeric: tabular-nums;
    -webkit-user-select: none;
    user-select: none;
  }
  .by {
    color: var(--dim);
    font-weight: 400;
  }
  /* V107-P5 Both names open their usercard, like names in chat. */
  .name,
  .pinner {
    cursor: pointer;
    border-radius: var(--r-inner);
  }
  .name:hover,
  .pinner:hover {
    text-decoration: underline;
  }
  .pinner:hover {
    color: var(--muted);
  }
  .name:focus-visible,
  .pinner:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: 1px;
  }
  .close {
    position: relative;
    display: grid;
    place-items: center;
    flex: none;
    width: 22px;
    height: 22px;
    padding: 0;
    background: none;
    border: 0;
    color: var(--dim);
  }
  .close::before {
    content: "";
    position: absolute;
    inset: -1px;
  }
  .close:hover {
    color: var(--text);
  }
  .text:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: 2px;
  }
  .text :global([data-link]) {
    cursor: pointer;
  }
</style>
