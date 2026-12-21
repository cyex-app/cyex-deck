<!-- One channel in the miner's table (1.31, 1.33, V114-50): grip, place, who it is and what it
     is doing, then points, session gain, time watched, streak, and buttons to star it (V114-47),
     set its switches (V114-53), skip it (W3) or take it off the list. The columns come from
     `--cols` on the table, so every row lines up. -->
<script lang="ts">
  import Avatar from '../../components/Avatar.svelte';
  import Icon from '../../components/Icon.svelte';
  import IconButton from '../../components/IconButton.svelte';
  import { tooltip } from '../../components/tooltip.svelte';
  import type { MinedChannel } from '../../ipc/bindings/MinedChannel';
  import type { TabChannel } from '../../ipc/bindings/TabChannel';
  import { formatNumber } from '../../lib/format';
  import { earnLines, formatGain, formatMinutes, formatStreak, subParts } from './channelSort';
  import MinerSwitches from './MinerSwitches.svelte';
  import { whoName, whoText } from '../../lib/who.svelte';

  interface Props {
    channel: TabChannel;
    /** What Rust knows about it, once looked up. */
    info?: MinedChannel;
    starred: boolean;
    /** Greyed out: a follow the miner skips (W3). */
    skipped?: boolean;
    /** The miner isn't running, so live or not isn't known. */
    idle?: boolean;
    /** Its place in the list, or none (a starred channel that isn't in it). */
    place?: number | null;
    /** The grip: draggable, shown but off (sorted), or not there (locked, follows). */
    grip?: 'on' | 'off' | 'none';
    onstar?: (on: boolean) => void;
    /** Up / Down on the grip. */
    onnudge?: (dir: -1 | 1) => void;
    /** With the button, so the confirm bubble can hang from it. */
    onremove?: (button: HTMLElement) => void;
    onskip?: (skip: boolean) => void;
    /** V110-U68 Found only for a badge: outside your list, never saved, no buttons. */
    helper?: boolean;
  }

  let { channel, info, starred, skipped = false, idle = false, place = null, grip = 'none', onstar, onnudge, onremove, onskip, helper = false }: Props = $props();

  const avatar = $derived(info?.avatar ?? null);
  const parts = $derived(subParts(info));
  const history = $derived(info ? earnLines(info.earned) : []);

  function gripKey(e: KeyboardEvent) {
    if (e.altKey || e.ctrlKey || e.metaKey || !onnudge) return;
    if (e.key !== 'ArrowUp' && e.key !== 'ArrowDown') return;
    e.preventDefault();
    onnudge(e.key === 'ArrowUp' ? -1 : 1);
  }
</script>

<div class="row" class:skipped class:mining={info?.mining} data-channel-id={channel.id}>
  <span class="c-grip">
    {#if grip === 'on'}
      <button
        class="grip"
        type="button"
        data-drag-handle
        aria-label={`Move ${whoText(channel.login, channel.name)}`}
        use:tooltip={{ label: 'Drag to reorder', hint: 'Or press Up and Down here.' }}
        onkeydown={gripKey}
      >
        <Icon name="grip" size={14} />
      </button>
    {:else if grip === 'off'}
      <button class="grip off" type="button" aria-disabled="true" aria-label={`Move ${whoText(channel.login, channel.name)}`} use:tooltip={'Back to list order to reorder'}>
        <Icon name="grip" size={14} />
      </button>
    {/if}
  </span>
  <span class="c-place num">{place ?? ''}</span>
  <div class="c-who">
    <Avatar src={avatar} name={channel.name} size={28} />
    <div class="who">
      <span class="line">
        <span class="name">{whoText(channel.login, channel.name)}</span>
        {#if helper}<span class="chip" use:tooltip={'Watched only to earn a badge. Not on your list.'}>For a badge</span>{/if}
        {#if info?.streak}<span class="chip" use:tooltip={'A watch streak is still to be had this stream.'}>Streak</span>{/if}
        {#if info?.drops}<span class="chip" use:tooltip={'Drops run here.'}>Drops</span>{/if}
      </span>
      <span class="sub">
        {#if info?.mining}
          <span class="state on"><Icon name="pickaxe" size={12} />Mining</span>
        {:else if info?.watching}
          <span class="state on"><Icon name="tv" size={12} />Watching here</span>
        {:else if info?.live}
          <span class="state"><span class="dot"></span>Live</span>
        {:else if info && !idle}
          <span class="state off">Offline</span>
        {/if}
        {#if parts}
          {#each parts as p (p.kind)}<span class="part p-{p.kind}">{p.text}</span>{/each}
        {/if}
      </span>
    </div>
  </div>
  <span class="c-points num">
    {#if info?.balance != null}<span use:tooltip={'Channel points'}>{formatNumber(info.balance)}</span>{:else}–{/if}
  </span>
  <span class="c-session num" class:pos={(info?.sessionGain ?? 0) > 0}>
    {#if history.length}
      <span use:tooltip={{ label: 'Earned this session', hint: history.join('\n') }}>{formatGain(info?.sessionGain ?? null)}</span>
    {:else}
      {formatGain(info?.sessionGain ?? null)}
    {/if}
  </span>
  <span class="c-watched num">{info && info.sessionMinutes > 0 ? formatMinutes(info.sessionMinutes) : '–'}</span>
  <span class="c-streak num">{formatStreak(info?.streakCount ?? null)}</span>
  <span class="c-btn">
    {#if onstar && !helper}
      <IconButton
        icon={starred ? 'starFilled' : 'star'}
        label={starred ? 'Unstar' : 'Star'}
        hint="Goes first by the Starred channels rule."
        size={14}
        active={starred}
        toggle
        onclick={() => onstar(!starred)}
      />
    {/if}
  </span>
  <span class="c-btn">{#if !helper}<MinerSwitches id={channel.id} name={whoName(channel.login, channel.name)} />{/if}</span>
  <span class="c-btn">
    {#if onskip && !helper}
      <IconButton
        icon={skipped ? 'eye' : 'eyeOff'}
        label={skipped ? 'Mine again' : 'Skip'}
        hint={skipped ? undefined : 'Skipped channels aren’t mined.'}
        size={14}
        onclick={() => onskip(!skipped)}
      />
    {:else if onremove && !helper}
      <IconButton icon="x" label="Take off the list" size={14} onclick={(e) => onremove(e.currentTarget as HTMLElement)} />
    {/if}
  </span>
</div>

<style>
  .row {
    display: grid;
    grid-template-columns: var(--cols);
    align-items: center;
    column-gap: 8px;
    padding: 4px 8px;
    border-radius: var(--r-inner-3);
    font-size: 0.85rem;
  }
  .row:hover {
    background: var(--surface-hover);
  }
  .row.mining {
    background: color-mix(in srgb, var(--accent) 8%, transparent);
  }
  .skipped {
    opacity: 0.55;
  }
  .num {
    text-align: right;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    color: var(--muted);
  }
  .c-place {
    color: var(--dim);
    font-size: 0.78rem;
  }
  .c-session.pos {
    color: var(--green);
  }
  .c-grip {
    display: flex;
  }
  .grip {
    display: inline-flex;
    padding: 2px;
    background: none;
    border: 0;
    border-radius: var(--r-hair-3);
    color: var(--dim);
    cursor: grab;
  }
  .grip:hover {
    color: var(--text);
  }
  .grip.off {
    cursor: not-allowed;
    opacity: 0.4;
  }
  .c-btn {
    display: flex;
    justify-content: center;
  }
  .c-who {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }
  .who {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .line {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .name {
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sub {
    display: flex;
    align-items: center;
    min-width: 0;
    overflow: hidden;
    color: var(--dim);
    font-size: 0.78rem;
    white-space: nowrap;
  }
  .state {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
  }
  .state.on {
    color: var(--accent-text);
    font-weight: 600;
  }
  .dot {
    width: 7px;
    height: 7px;
    background: var(--live);
    border-radius: 50%;
  }
  .part {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .part::before {
    content: ' · ';
    white-space: pre;
  }
  .p-stream {
    flex-shrink: 0;
  }
  /* Tight: the title goes, then the viewers, then the game is cut. */
  .p-viewers {
    flex-shrink: 100;
    min-width: 0;
  }
  .p-game {
    flex-shrink: 0;
    max-width: 60%;
  }
  /* The title gives way long before the game does. */
  .p-title {
    flex-shrink: 1000;
    min-width: 0;
  }
  .chip {
    flex-shrink: 0;
    padding: 0 6px;
    border: 1px solid var(--border-strong);
    border-radius: var(--r-control);
    color: var(--muted);
    font-size: 0.72rem;
  }

  /* V114-50 Narrow: Watched and Streak go first, then Session, then the title. */
  @container miner (max-width: 640px) {
    .c-watched,
    .c-streak {
      display: none;
    }
  }
  @container miner (max-width: 540px) {
    .c-session {
      display: none;
    }
  }
  @container miner (max-width: 460px) {
    .p-title {
      display: none;
    }
  }
</style>
