<!-- V108-N23 Above the message box when the account has a watch streak it can share here.
     Share posts Twitch's own streak notice (no message: Twitch's share takes none); nothing is
     sent until it's pressed. The x, or Escape while focus is in it, hides it for the run.
     V114-05 Laid out like the resub banner in its own colour, with no countdown: it stays until
     shared or dismissed, and waits while the resub banner is up (`held`).
     V114-06 Says what it offers to the Bits menu (`banners`), which can bring a waved one back. -->

<script lang="ts">
  import Icon from '../../components/Icon.svelte';
  import { everyShown } from '../../lib/awake';
  import { tooltip } from '../../components/tooltip.svelte';
  import type { Streak } from '../../ipc/bindings/Streak';
  import { subsIpc } from '../../ipc/subs';
  import { accounts } from '../../lib/accounts.svelte';
  import { errorText } from '../../lib/errors';
  import { formatNumber } from '../../lib/format';
  import { latest } from '../../lib/latest';
  import { toast } from '../../lib/toast.svelte';
  import { tabs } from '../tabs/tabs.svelte';
  import { bannerKey, banners, waved } from './streakBanner.svelte';
  import { shown, streakShort, streakText } from './streakShare';

  interface Props {
    account: string | null;
    login: string;
    /** The chat's channel id; the share needs it. */
    channelId: string | null;
    /** V114-05 The resub banner is showing: this one waits behind it. */
    held?: boolean;
  }

  let { account, login, channelId, held = false }: Props = $props();

  /** Re-read every minute while the channel is live (the app’s live state), as a fallback
   * to the PubSub topic. A failed read doesn’t stop it. */
  const POLL_MS = 60_000;

  let streak = $state<Streak | null>(null);
  let busy = $state(false);
  let row = $state<HTMLElement>();
  const reads = latest();

  const ready = $derived(account !== null && accounts.can('subs', account));
  /** Who the shown answer was asked for. */
  let asked = $state({ account: null as string | null, login: '' });
  /** V114-06 What the row would offer, waved off or not. */
  const offer = $derived(shown(streak, { ...asked, channelId: null }, { account, login, channelId }, () => false));
  const milestone = $derived(offer && !waved.has(offer.id) ? offer : null);

  // V114-06 Tells the Bits menu what this chat's banner is doing.
  $effect(() => {
    const key = bannerKey(account, login);
    banners.set(key, { id: offer?.id ?? null, visible: !!milestone && !held, held });
    return () => banners.delete(key);
  });

  async function load() {
    const [a, l] = [account, login];
    if (!a || !ready) return;
    const current = reads.begin();
    try {
      const next = await subsIpc.streak(a, l);
      if (current()) {
        asked = { account: a, login: l };
        streak = next;
      }
    } catch {
      // A failed read leaves what is shown; the next event or the next poll tries again.
    }
  }

  $effect(() => {
    const a = account;
    void login;
    streak = null;
    reads.cancel();
    if (!a || !ready) return;
    void load();
    void subsIpc.watchStreak(a, true).catch(() => {});
    const off = subsIpc.onStreak((e) => {
      if (e.account === a && (!channelId || e.channelId === channelId)) void load();
    });
    const stop = everyShown(() => {
      if (streak?.live || (channelId && tabs.live[channelId]?.stream)) void load();
    }, POLL_MS);
    return () => {
      stop();
      void off.then((f) => f());
      void subsIpc.watchStreak(a, false).catch(() => {});
    };
  });

  async function share() {
    // The channel Twitch answered for (the chat's own id can still be loading).
    const channel = channelId ?? streak?.channelId;
    if (!account || !channel || !milestone || busy) return;
    const m = milestone;
    busy = true;
    try {
      await subsIpc.shareStreak(account, channel, m.id, m.value);
      handBack(() => waved.add(m.id));
      toast.success('Shared in chat.');
    } catch (e) {
      // A refusal is kept out by the app, so the read again drops the row; a network error
      // keeps it (the button works again) and says why.
      toast.error(errorText(e));
      const box = focusedBox();
      await load();
      if (milestone?.id !== m.id) box?.focus();
    } finally {
      busy = false;
    }
  }

  function dismiss() {
    const m = milestone;
    if (m) handBack(() => waved.add(m.id));
  }

  /** Hides the row; focus inside it goes to the message box, not the page. */
  function handBack(hide: () => void) {
    const box = focusedBox();
    hide();
    box?.focus();
  }

  /** The message box, when focus is inside the banner. */
  function focusedBox() {
    return row?.contains(document.activeElement) ? row.parentElement?.querySelector<HTMLTextAreaElement>('.input textarea') : null;
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      dismiss();
    }
  }
</script>

{#if milestone && !held}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div class="banner" role="group" aria-label="Watch streak" bind:this={row} {onkeydown}>
    <span class="zap"><Icon name="zap" size={14} /></span>
    <span class="text"><span class="long">{streakText(milestone.value, formatNumber)}</span><span class="short">{streakShort(milestone.value, formatNumber)}</span></span>
    <button
      class="share"
      disabled={busy}
      aria-busy={busy}
      use:tooltip={{ label: 'Share in chat', hint: 'Twitch posts it in this chat for everyone.' }}
      onclick={share}>{busy ? 'Sharing' : 'Share'}</button
    >
    <button class="icon" aria-label="Not now" use:tooltip={{ label: 'Not now', hint: 'Esc' }} onclick={dismiss}><Icon name="x" size={13} /></button>
  </div>
{/if}

<style>
  /* V114-05 The resub banner's layout (subs/ResubBanner.svelte) in the streak's warm colour. */
  .banner {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0 10px 6px;
    padding: 6px 6px 6px 10px;
    background: color-mix(in srgb, var(--yellow) 8%, var(--surface));
    border-radius: var(--r-surface);
    font-size: 0.8rem;
    animation: in var(--base) ease-out;
    container-type: inline-size;
  }
  .zap {
    display: grid;
    flex: none;
    color: var(--yellow);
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
  .short {
    display: none;
  }
  /* Narrow chat: "5-stream streak". */
  @container (max-width: 279px) {
    .long {
      display: none;
    }
    .short {
      display: inline;
    }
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
  .share:hover:not(:disabled) {
    background: var(--surface);
    border-color: var(--accent-border);
  }
  .share:active:not(:disabled) {
    opacity: 0.6;
    transition: none;
  }
  .share:disabled {
    color: var(--dim);
  }
  .icon {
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
