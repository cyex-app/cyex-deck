<!-- 1.28, V113-07 Above the message box when Twitch lets you announce a resub here, like
     twitch.tv: "It's your 24-month sub anniversary!" with Share and ⋮. Share turns the
     message box into the share box (`share`, a send override): Enter or the send button
     shares what's typed, empty is fine. Esc or × goes back to chat.
     V113-10 A bar along the bottom counts down a minute on screen, then it hides until the
     channel's next stream, like "Hide until next visit". Hover, focus, sharing or Pin stop it. -->
<script lang="ts">
  import Checkbox from '../../components/Checkbox.svelte';
  import Icon from '../../components/Icon.svelte';
  import { openMenuAt, type MenuEntry } from '../../components/menu.svelte';
  import { tooltip } from '../../components/tooltip.svelte';
  import type { ResubShare as Resub } from '../../ipc/bindings/ResubShare';
  import { subsIpc } from '../../ipc/subs';
  import { accounts } from '../../lib/accounts.svelte';
  import { everyShown } from '../../lib/awake';
  import { formatNumber } from '../../lib/format';
  import { toast } from '../../lib/toast.svelte';
  import type { SendOverride } from '../chat/sendOverride';
  import { tabs } from '../tabs/tabs.svelte';
  import { whoName } from '../../lib/who.svelte';
  import {
    AUTO_HIDE_MS,
    alertKey,
    anniversaryText,
    countdownLeft,
    hiddenUntilStream,
    resubLater,
    resubSkips,
    shareText,
    showsAlert,
    streakLabel,
  } from './resubAlert';

  interface Props {
    account: string | null;
    login: string;
    /** Set while sharing: the message box sends to the share instead of chat. */
    share?: SendOverride | null;
    /** V114-05 True while the banner shows; the watch streak banner waits behind it. */
    active?: boolean;
  }

  let { account, login, share = $bindable(null), active = $bindable(false) }: Props = $props();

  let resub = $state<Resub | null>(null);
  /** The channel's display name, from the same read. */
  let name = $state('');
  let sharing = $state(false);
  let withStreak = $state(true);
  /** Bumped when a skip or a "later" is saved, so the stored ones are read again. */
  let saved = $state(0);
  /** "Pin this here": the chat whose countdown is off, while it stays open. */
  let pinnedKey = $state('');
  let row = $state<HTMLElement>();

  const key = $derived(account ? alertKey(account, login) : '');
  const skipped = $derived((void saved, key ? resubSkips.get(key) : null));
  const hiddenAt = $derived((void saved, key ? resubLater.get(key) : null));
  /** When the channel's current stream started, from the last live check. */
  const streamStart = $derived(Object.values(tabs.live).find((c) => c.login === login.toLowerCase())?.stream?.startedAt ?? null);
  const shown = $derived(account && resub && showsAlert(resub.id, skipped, hiddenUntilStream(hiddenAt, streamStart)) ? resub : null);
  const pinned = $derived(!!key && pinnedKey === key);

  $effect(() => {
    active = !!shown;
  });

  // V113-10 The countdown: time on screen, paused while hovered, focused, sharing or pinned,
  // and while the banner isn't in view (another tab, a hidden window).
  let elapsed = $state(0);
  let hovered = $state(false);
  let focused = $state(false);
  let inView = $state(false);
  let pageShown = $state(typeof document === 'undefined' || document.visibilityState === 'visible');
  const running = $derived(!!shown && !sharing && !pinned && !hovered && !focused && inView && pageShown);

  $effect(() => {
    void key;
    void shown?.id;
    elapsed = 0;
  });

  $effect(() => {
    const onVis = () => (pageShown = document.visibilityState === 'visible');
    document.addEventListener('visibilitychange', onVis);
    return () => document.removeEventListener('visibilitychange', onVis);
  });

  $effect(() => {
    const el = row;
    if (!el) return;
    const io = new IntersectionObserver(([e]) => (inView = !!e?.isIntersecting));
    io.observe(el);
    return () => io.disconnect();
  });

  $effect(() => {
    if (!running) return;
    const k = key;
    let last = performance.now();
    // A tick never counts more than a second, so a late one (a busy or hidden page) can't skip ahead.
    return everyShown(() => {
      const now = performance.now();
      elapsed += Math.min(now - last, 1000);
      last = now;
      if (elapsed >= AUTO_HIDE_MS) hideLater(k);
    }, 200);
  });

  /** Hidden until the channel's next stream, kept on this PC. */
  function hideLater(k: string) {
    resubLater.set(k, Date.now());
    saved++;
  }
  /** Without a chat sign-in there is no message box to type in. */
  const canType = $derived(account !== null && accounts.can('sendChat', account));

  $effect(() => {
    const [a, l] = [account, login];
    resub = null;
    sharing = false;
    if (!a || !accounts.can('subs', a)) return;
    subsIpc
      .channel(a, l)
      .then((c) => {
        if (a === account && l === login) {
          resub = c?.resub ?? null;
          name = c?.channel.name || l;
        }
      })
      .catch(() => {});
  });

  $effect(() => {
    const r = shown;
    const [a, l] = [account, login];
    if (!sharing || !r || !a) {
      share = null;
      return;
    }
    share = {
      label: 'Share',
      icon: 'star',
      placeholder: 'Add a message (optional)',
      run: (text) => send(a, l, r, text),
      cancel: () => (sharing = false),
    };
    return () => (share = null);
  });

  /** Errors go back to the message box, which shows them and keeps the text. */
  async function send(a: string, l: string, r: Resub, text: string) {
    await subsIpc.shareResub(a, l, r.id, text, withStreak && r.streak !== null);
    toast.success('Shared in chat.');
    if (a === account && l === login && resub?.id === r.id) {
      resub = null;
      sharing = false;
    }
  }

  function menu(): MenuEntry[] {
    const k = key;
    const r = shown;
    if (!r) return [];
    return [
      ...(pinned
        ? []
        : [{ label: 'Pin this here', icon: 'pin' as const, note: 'Stays until you share or hide it.', run: () => (pinnedKey = k) }]),
      {
        label: 'Hide until next visit',
        icon: 'eyeOff',
        note: 'Comes back when the stream starts again.',
        run: () => handBack(() => hideLater(k)),
      },
      {
        label: 'Skip this month',
        icon: 'bellOff',
        note: 'Comes back with your next resub.',
        run: () =>
          handBack(() => {
            resubSkips.set(k, r.id);
            saved++;
          }),
      },
    ];
  }

  /** Hides the banner; focus inside it goes to the message box, not the page. */
  function handBack(hide: () => void) {
    const box = row?.contains(document.activeElement) ? messageBox() : null;
    hide();
    box?.focus();
  }

  function messageBox() {
    return row?.parentElement?.querySelector<HTMLTextAreaElement>('.input textarea') ?? null;
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape' && sharing) {
      e.preventDefault();
      e.stopPropagation();
      sharing = false;
      messageBox()?.focus();
    }
  }
</script>

{#if shown}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
    class="banner"
    class:sharing
    role="group"
    aria-label="Sub anniversary"
    bind:this={row}
    {onkeydown}
    onpointerenter={() => (hovered = true)}
    onpointerleave={() => (hovered = false)}
    onfocusin={() => (focused = true)}
    onfocusout={(e) => (focused = !!row?.contains(e.relatedTarget as Node | null))}
  >
    <span class="star"><Icon name="star" size={14} /></span>
    {#if sharing}
      <div class="body">
        <b>Share your sub anniversary in chat!</b>
        <span class="sub">{shareText(whoName(login, name || login), shown.months, formatNumber)}</span>
        {#if shown.streak}
          <Checkbox checked={withStreak} label={streakLabel(shown.streak, formatNumber)} onchange={(v) => (withStreak = v)} />
        {/if}
      </div>
      <button
        class="icon"
        aria-label="Stop sharing"
        use:tooltip={{ label: 'Close', hint: 'Esc' }}
        onclick={() => {
          sharing = false;
          messageBox()?.focus();
        }}><Icon name="x" size={13} /></button
      >
    {:else}
      <span class="text">{anniversaryText(shown.months, shown.gift, formatNumber)}</span>
      {#if canType}
        <button class="share" use:tooltip={{ label: 'Share in chat', hint: 'Type a message, then Enter.' }} onclick={() => (sharing = true)}
          >Share</button
        >
      {/if}
      <button class="icon" aria-label="Anniversary options" aria-haspopup="menu" use:tooltip={{ label: 'More' }} onclick={(e) => openMenuAt(e, menu())}
        ><Icon name="moreV" size={13} /></button
      >
      {#if !pinned}
        <span class="timer" aria-hidden="true" style:transform="scaleX({countdownLeft(elapsed)})"></span>
      {/if}
    {/if}
  </div>
{/if}

<style>
  .banner {
    position: relative;
    overflow: hidden;
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0 10px 6px;
    padding: 6px 6px 6px 10px;
    background: color-mix(in srgb, var(--twitch) 8%, var(--surface));
    border-radius: var(--r-surface);
    font-size: 0.8rem;
    animation: in var(--base) ease-out;
  }
  .banner.sharing {
    align-items: flex-start;
  }
  .star {
    display: grid;
    flex: none;
    color: var(--twitch);
  }
  .sharing .star {
    padding-top: 2px;
  }
  .text {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    color: var(--text);
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .body {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
    color: var(--text);
  }
  .sub {
    color: var(--muted);
  }
  .body > :global(.check) {
    margin-top: 2px;
  }
  .share {
    flex: none;
    height: 22px;
    padding: 0 8px;
    background: none;
    border: 1px solid var(--border-strong);
    border-radius: var(--r-compact);
    color: var(--text);
    font: inherit;
    font-weight: 600;
    transition:
      background var(--fast),
      border-color var(--fast);
  }
  .share:hover {
    background: var(--surface);
    border-color: var(--accent-border);
  }
  .share:active {
    opacity: 0.6;
    transition: none;
  }
  .icon {
    position: relative;
    display: grid;
    place-items: center;
    flex: none;
    width: 22px;
    height: 22px;
    padding: 0;
    background: none;
    border: 0;
    border-radius: var(--r-compact);
    color: var(--dim);
  }
  .icon:hover {
    color: var(--text);
  }
  .icon:active {
    opacity: 0.6;
    transition: none;
  }
  /* V113-10 The countdown along the bottom edge; it only shrinks, no animation. */
  .timer {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 2px;
    background: var(--twitch);
    transform-origin: left;
  }
  @keyframes in {
    from {
      opacity: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .banner {
      animation: none;
    }
  }
</style>
