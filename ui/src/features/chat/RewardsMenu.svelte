<!-- Channel points (1.9, 1.40): balance next to the message box and the rewards menu,
     with power-ups paid in Bits (1.42) on a second page. Redeeming needs the account's
     GQL sign-in; without one the menu only lists rewards. The balance follows Hermes
     (points earned, chests, 08). -->
<script lang="ts">
  import { enterKey } from '../../lib/keys';
  import Button from '../../components/Button.svelte';
  import NeedsSignIn from '../../components/NeedsSignIn.svelte';
  import Icon from '../../components/Icon.svelte';
  import Popover from '../../components/Popover.svelte';
  import Segmented from '../../components/Segmented.svelte';
  import { tooltip } from '../../components/tooltip.svelte';
  import { chatIpc } from '../../ipc/chat';
  import { minerIpc } from '../../ipc/miner';
  import type { Points } from '../../ipc/bindings/Points';
  import { accounts } from '../../lib/accounts.svelte';
  import { formatNumber } from '../../lib/format';
  import { ARROWS, nearest } from '../../lib/gridNav';
  import { gate } from '../../lib/gate.svelte';
  import { everyShown } from '../../lib/awake';
  import { settings } from '../../lib/settings.svelte';
  import { toast } from '../../lib/toast.svelte';
  import EmotePick from './EmotePick.svelte';
  import { btnMemo, remember } from './btnCache';
  import PointsChart from './PointsChart.svelte';
  import PowerUps from './PowerUps.svelte';
  import { ordered, pinsOf, togglePin, whyNot } from './rewardPins';
  import { blocked, NOT_ENOUGH, short } from './rewards';
  import type { ChatRoom } from './room.svelte';
  import Loading from '../../components/Loading.svelte';

  /** V108-F55 Arrows move through the tiles as they sit (three a row), not one long list. */
  function gridKey(e: KeyboardEvent) {
    const dir = ARROWS[e.key];
    if (!dir || e.ctrlKey || e.altKey || e.metaKey) return;
    const tiles = [...(e.currentTarget as HTMLElement).querySelectorAll<HTMLElement>('.reward:not(:disabled)')];
    const at = tiles.indexOf(document.activeElement as HTMLElement);
    if (at < 0) return;
    const to = nearest(tiles.map((t) => t.getBoundingClientRect()), at, dir);
    // At an edge the menu's own keys go on, e.g. up to the Pay with switch.
    if (to < 0) return;
    e.preventDefault();
    e.stopPropagation();
    tiles[to].focus();
  }

  /** V108-C40b `locked`: why redeeming is off while the chat box is locked ('' when it isn't). */
  let { room, locked = '' }: { room: ChatRoom; locked?: string } = $props();

  interface Choice {
    id: string;
    title: string;
    cost: number;
    color: string;
    image: string | null;
    prompt: string | null;
    needsText: boolean;
    /** The reward picks an emote. */
    emote?: 'unlock' | 'modify';
    /** V114-29 Why it can't be redeemed now, or null. */
    reason: string | null;
  }

  /** Built-in rewards this app can redeem. */
  const AUTOMATIC: Record<string, { title: string; needsText: boolean; emote?: 'unlock' | 'modify' }> = {
    SEND_HIGHLIGHTED_MESSAGE: { title: 'Highlight my message', needsText: true },
    SINGLE_MESSAGE_BYPASS_SUB_MODE: { title: 'Send a message in sub-only mode', needsText: true },
    RANDOM_SUB_EMOTE_UNLOCK: { title: 'Unlock a random sub emote', needsText: false },
    CHOSEN_SUB_EMOTE_UNLOCK: { title: 'Unlock a sub emote', needsText: false, emote: 'unlock' },
    CHOSEN_MODIFIED_SUB_EMOTE_UNLOCK: { title: 'Modify an emote', needsText: false, emote: 'modify' },
  };

  let open = $state(false);
  let points = $state<Points | null>(null);
  let loaded = $state(false);
  /** V107-H1d The first read answered (or failed): only then is "no points" known. */
  let settled = $state(false);
  /** The first read failed: "no points" is not known, so the button stays and nothing is remembered. */
  let failed = $state(false);
  // V107-My Last look at this channel: the button keeps its spot (or stays gone) while it loads.
  // svelte-ignore state_referenced_locally
  const seen = btnMemo(room.login);
  let picked = $state<Choice | null>(null);
  let text = $state('');
  let emote = $state<string | null>(null);
  let busy = $state(false);
  let page = $state<'points' | 'bits'>('points');
  /** V114-29 This channel's pinned rewards, read when the menu opens. */
  let pins = $state<string[]>([]);
  /** V114-29 The clock cooldown reasons are judged by; ticks while the menu is open. */
  let now = $state(Date.now());
  $effect(() => {
    if (!open) return;
    now = Date.now();
    return everyShown(() => (now = Date.now()), 15_000);
  });

  const canRedeem = $derived(room.account !== null && accounts.can('points', room.account));
  const name = $derived(points?.name ?? seen.pointsName ?? 'Channel points');
  const icon = $derived(points ? points.icon : (seen.pointsIcon ?? null));
  const balance = $derived(points?.balance ?? null);

  const choices = $derived.by((): Choice[] => {
    if (!points) return [];
    const auto = points.automatic
      .filter((r) => AUTOMATIC[r.kind])
      .map((r) => ({
        id: r.id,
        title: AUTOMATIC[r.kind].title,
        cost: r.cost,
        color: r.color,
        image: r.image,
        prompt: null,
        needsText: AUTOMATIC[r.kind].needsText,
        emote: AUTOMATIC[r.kind].emote,
        reason: whyNot(r.reason, r.cooldownUntil, now),
      }));
    const custom = points.custom.map((r) => ({
      id: r.id,
      title: r.title,
      cost: r.cost,
      color: r.color,
      image: r.image,
      prompt: r.prompt,
      needsText: r.inputRequired,
      reason: whyNot(r.reason, r.cooldownUntil, now),
    }));
    // V114-29 Pinned first, then by cost; the ones that can't be redeemed now come last, greyed with why.
    return ordered([...auto, ...custom], pins);
  });

  /** Nothing to show: no points here, or none and nothing to redeem. */
  const away = $derived(
    !open && (settled && !points ? !failed : points ? points.balance === 0 && !choices.length : seen.pointsAway === true),
  );
  $effect(() => {
    if (settled && !failed && !open) {
      remember(room.login, { pointsAway: away, pointsIcon: points?.icon ?? null, pointsName: points?.name ?? undefined });
    }
  });

  // V101-13 The channel's own points icon, and the balance with a GQL sign-in, show
  // next to the box once the chat is open, from what joining already loaded.
  $effect(() => {
    if (room.view && !loaded) void load(false);
  });

  $effect(() => {
    const off = minerIpc.onBalance((b) => {
      if (points && b.account === room.account && b.channelId === room.state.channelId) {
        points = { ...points, balance: b.balance };
      }
    });
    return () => void off.then((f) => f());
  });

  /** `fresh`: rewards as they are now, not as they were when the chat opened. */
  async function load(fresh = true) {
    loaded = true;
    try {
      points = await chatIpc.points(room.view, fresh);
      failed = false;
    } catch {
      if (fresh) points = null;
      failed = true;
    } finally {
      settled = true;
    }
  }

  function toggle() {
    open = !open;
    picked = null;
    page = 'points';
    if (open) {
      pins = pinsOf(room.login);
      void load();
    }
  }

  /** Every reward asks once more before spending points. */
  function pick(c: Choice) {
    if (!canRedeem || c.reason || locked) return;
    picked = c;
    text = '';
    emote = null;
  }

  /** V110-F84 One answer for the Redeem button and for Enter in the text field. */
  const ready = $derived(
    !!picked && !busy && !locked && !(picked.needsText && !text.trim()) && !(picked.emote && !emote),
  );

  async function redeem() {
    if (!picked || !ready) return;
    // V107-H11b Known to fail: say so here, Twitch isn't asked.
    const no = blocked(picked.cost, balance);
    if (no) return void toast.error(no);
    busy = true;
    try {
      toast.info(
        await chatIpc.redeem(room.view, picked.id, picked.needsText ? text : undefined, emote ?? undefined),
      );
      // V114-29 Setting "Close rewards after redeeming"; off keeps the list for the next one.
      if (settings.v.chat.rewardsClose) open = false;
      picked = null;
      void load();
    } catch (e) {
      gate.fail(e, room.account);
    } finally {
      busy = false;
    }
  }
</script>

<div class="points" hidden={away}>
  <button
    class="trigger"
    aria-label={name}
    aria-haspopup="menu"
    aria-expanded={open}
    onclick={toggle}
    use:tooltip={{
      label: points?.balance != null ? `${name} · ${formatNumber(points.balance)}` : name,
      hint: 'Rewards you can redeem here.',
    }}
  >
    {#if icon}<img src={icon} alt="" />{:else}<Icon name="points" size={16} />{/if}
  </button>
  <Popover bind:open align="start" side="above" role="menu" label={name}>
    <div class="menu">
      <!-- A key the segment handled stays there: the menu would move focus a second time. -->
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <header onkeydown={(e) => e.defaultPrevented && e.stopPropagation()}>
        {#if canRedeem}
          <Segmented
            label="Pay with"
            options={[
              { value: 'points', label: name },
              { value: 'bits', label: 'Power-ups' },
            ]}
            value={page}
            onchange={(v) => (page = v)}
          />
        {:else}
          <strong>{name}</strong>
        {/if}
        {#if points?.balance != null && page === 'points'}<span class="balance">{formatNumber(points.balance)}</span>{/if}
      </header>
      <!-- V114-35 -->
      {#if page === 'points'}<PointsChart view={room.view} balance={points?.balance ?? null} />{/if}
      {#if !canRedeem}
        <!-- V102-20 -->
        <p class="note locked"><NeedsSignIn kind="gql" account={room.account} text="Redeeming needs it." /></p>
      {/if}
      {#if locked}<p class="note">{locked}</p>{/if}
      {#if page === 'bits'}
        <PowerUps {room} {locked} ondone={() => settings.v.chat.rewardsClose && (open = false)} />
      {:else if picked}
        <div class="confirm">
          <div class="title">{picked.title} · {formatNumber(picked.cost)}</div>
          {#if picked.prompt}<p class="note">{picked.prompt}</p>{/if}
          {#if short(picked.cost, balance)}
            <p class="note lack">{NOT_ENOUGH}. You have {formatNumber(balance ?? 0)}.</p>
          {/if}
          {#if picked.emote}
            <EmotePick view={room.view} kind={picked.emote} bind:picked={emote} />
          {/if}
          {#if picked.needsText}
            <!-- svelte-ignore a11y_autofocus -->
            <input
              class="field"
              bind:value={text}
              maxlength="500"
              placeholder="Your message"
              autofocus
              data-draft={text ? '' : undefined}
              onkeydown={(e) => enterKey(e) && void redeem()}
            />
          {/if}
          <div class="actions">
            <Button small variant="ghost" onclick={() => (picked = null)}>Back</Button>
            <Button
              small
              variant="primary"
              disabled={!ready}
              onclick={redeem}
            >
              Redeem
            </Button>
          </div>
        </div>
      {:else if !loaded}
        <Loading />
      {:else if !choices.length}
        <p class="note">No rewards here.</p>
      {:else}
        <span id="lack-{room.login}" class="sr">{NOT_ENOUGH}</span>
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div class="grid" onkeydown={gridKey}>
          {#each choices as c (c.id)}
            <!-- Paused or on cooldown is already greyed: one reason at a time. -->
            {@const lack = !c.reason && short(c.cost, balance)}
            {@const pinned = pins.includes(c.id)}
            <div class="cell">
            <button
              class="reward"
              class:lack
              aria-disabled={lack ? 'true' : undefined}
              aria-describedby={lack ? `lack-${room.login}` : undefined}
              disabled={!canRedeem || !!c.reason || !!locked}
              style:--rc={c.color}
              onclick={() => pick(c)}
              use:tooltip={{ label: c.title, hint: locked || c.reason || (lack ? NOT_ENOUGH : (c.prompt ?? undefined)) }}
            >
              <span class="tile">{#if c.image}<img src={c.image} alt="" />{/if}</span>
              <span class="rt">{c.title}</span>
              <!-- V107-H11b Still clickable: the confirm says it again. -->
              <span class="cost">{#if lack}<Icon name="lock" size={10} />{/if}{formatNumber(c.cost)}</span>
              {#if c.reason}<span class="why">{c.reason}</span>{/if}
            </button>
            <!-- V114-29 -->
            <button
              class="pin"
              class:on={pinned}
              aria-pressed={pinned}
              aria-label={pinned ? `Unpin ${c.title}` : `Pin ${c.title}`}
              onclick={() => (pins = togglePin(room.login, c.id))}
              use:tooltip={pinned ? 'Unpin' : 'Pin to the top'}
            >
              <Icon name={pinned ? 'pinFilled' : 'pin'} size={11} />
            </button>
            </div>
          {/each}
        </div>
      {/if}
    </div>
  </Popover>
</div>

<style>
  .points {
    position: relative;
  }
  .trigger {
    display: flex;
    align-items: center;
    gap: 5px;
    width: 30px;
    height: 34px;
    justify-content: center;
    padding: 0;
    background: none;
    border: 1px solid transparent;
    border-radius: var(--r-control);
    color: var(--muted);
    font-size: 0.8rem;
    font-weight: 700;
  }
  @container chat (max-width: 260px) {
    .trigger {
      width: 28px;
    }
  }
  .trigger:hover {
    background: var(--surface-hover);
    color: var(--text);
  }
  .trigger img {
    width: 16px;
    height: 16px;
  }
  .menu {
    width: 320px;
    padding: 6px;
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 8px;
  }
  .balance {
    font-weight: 700;
    color: var(--twitch);
  }
  .note {
    margin: 4px 0 8px;
    color: var(--dim);
    font-size: 0.8rem;
  }
  .note.locked {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 6px;
    max-height: 300px;
    overflow-y: auto;
  }
  .cell {
    position: relative;
    display: flex;
  }
  .cell > .reward {
    flex: 1;
    min-width: 0;
  }
  .pin {
    position: absolute;
    top: 3px;
    right: 3px;
    display: grid;
    place-items: center;
    width: 18px;
    height: 18px;
    padding: 0;
    background: var(--surface);
    border: 0;
    border-radius: var(--r-inner-3);
    color: var(--muted);
    opacity: 0;
  }
  .cell:hover .pin,
  .pin:focus-visible,
  .pin.on {
    opacity: 1;
  }
  .pin:hover {
    color: var(--text);
  }
  .why {
    color: var(--muted);
    font-size: 0.7rem;
    text-align: center;
  }
  .reward {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    padding: 6px 4px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--r-inner-3);
    font-size: 0.75rem;
  }
  .reward:hover:not(:disabled) {
    border-color: var(--rc);
  }
  .reward:disabled {
    opacity: 0.45;
  }
  .tile {
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    background: var(--rc);
    border-radius: var(--r-surface);
  }
  .tile img {
    width: 28px;
    height: 28px;
  }
  .rt {
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    text-align: center;
  }
  .cost {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    max-width: 100%;
    line-height: 14px;
    color: var(--dim);
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }
  /* Short on points: same tile, cost struck and muted, icon and title dimmed by colour. */
  .reward.lack .cost {
    color: var(--muted);
    text-decoration: line-through;
    text-decoration-thickness: 1px;
  }
  .reward.lack .rt {
    color: var(--muted);
  }
  .reward.lack .tile {
    background: color-mix(in srgb, var(--rc) 45%, var(--surface));
  }
  .reward.lack .tile img {
    filter: saturate(0.6);
  }
  .note.lack {
    color: var(--muted);
  }
  .confirm .title {
    font-weight: 700;
    margin-bottom: 6px;
  }
  .confirm .field {
    width: 100%;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 6px;
    margin-top: 8px;
  }
</style>
