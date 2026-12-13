<!-- V115-ST5 The Stats view: header with the page switch and range, the first-run screen, the
     off line, the streamer-mode cover, and a back stack for channel, category and day pages.
     No timers: it reads again on `stats:changed` and after a delete. Everything stays local. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import Button from '../../components/Button.svelte';
  import IconButton from '../../components/IconButton.svelte';
  import Segmented from '../../components/Segmented.svelte';
  import Select from '../../components/Select.svelte';
  import { keyTaken } from '../../lib/escape';
  import { statsIpc, type WatchStatus } from '../../ipc/stats';
  import Categories from './Categories.svelte';
  import CategoryPage from './CategoryPage.svelte';
  import ChannelPage from './ChannelPage.svelte';
  import Channels from './Channels.svelte';
  import Chat from './Chat.svelte';
  import DayPage from './DayPage.svelte';
  import FirstRun from './FirstRun.svelte';
  import { lookups } from './lookup.svelte';
  import { dayLabel, RANGES, type RangeKey } from './format';
  import History from './History.svelte';
  import Milestones from './Milestones.svelte';
  import Overview from './Overview.svelte';
  import { patchStats, statsHidden, statsPrefs } from './prefs.svelte';
  import type { StatsNav } from './resume';
  import StreamerCover from './StreamerCover.svelte';
  import Streams from './Streams.svelte';
  import { S } from './strings';
  import { PAGES, RANGED, type StatsPage, statsPlace } from './view.svelte';
  import './layout.css';

  interface Props {
    /** Opens Settings › Stats. */
    onsettings: () => void;
    nav: StatsNav;
  }

  let { onsettings, nav }: Props = $props();

  let status = $state.raw<WatchStatus | null>(null);
  let width = $state(1200);
  /** "Show anyway" in streamer mode, until the view closes. */
  let shownAnyway = $state(false);
  let scroller = $state<HTMLElement>();

  const on = $derived(statsPrefs().enabled);
  const hidden = $derived(statsHidden() && !shownAnyway);
  const first = $derived(!!status && !on && !status.hasData);
  const sub = $derived(statsPlace.sub);
  const narrow = $derived(width < 720);
  const ranged = $derived(sub ? sub.kind !== 'day' : RANGED.has(statsPlace.page));

  async function readStatus() {
    try {
      status = await statsIpc.status();
    } catch {
      // Shown as the first-run screen until it reads.
    }
  }

  // Again when stats turn on or off, and after every write or delete.
  $effect(() => {
    void on;
    void statsPlace.rev;
    void readStatus();
  });

  // V115-ST17/ST20 Names and box art the rows ask for, through the app's own lookups. Set
  // before the pages mount: their effects ask at once.
  // svelte-ignore state_referenced_locally
  lookups.use(nav.lookup);

  let root = $state<HTMLElement>();

  // V115-ST23 The mouse's back button steps back inside Stats first. Window capture runs before
  // the window's own history (lib/navHistory), which then never sees it; with nothing to step
  // back to, it passes on and leaves Stats as before. Not while a dialog or sheet is on top.
  statsPlace.entered();
  onMount(() => {
    const up = (e: MouseEvent) => {
      if (e.button !== 3 || !statsPlace.canBack) return;
      const t = e.target instanceof Element ? e.target : null;
      if (t?.closest('[role="dialog"], [aria-modal="true"]') && !root?.contains(t)) return;
      e.preventDefault();
      e.stopPropagation();
      back();
    };
    window.addEventListener('mouseup', up, true);
    return () => window.removeEventListener('mouseup', up, true);
  });

  onMount(() => {
    let stop: (() => void) | undefined;
    let gone = false;
    void statsIpc.onChanged(() => statsPlace.changed()).then((un) => (gone ? un() : (stop = un)));
    return () => {
      gone = true;
      stop?.();
    };
  });

  function turnOn() {
    void patchStats({ enabled: true });
  }

  function pick(page: StatsPage) {
    statsPlace.go(page);
    scroller?.scrollTo({ top: 0 });
  }

  function back() {
    if (statsPlace.back()) scroller?.scrollTo({ top: 0 });
  }

  /** Escape: off a channel, category or day page. Alt+Left: Back, across page switches too. */
  function onkeydown(e: KeyboardEvent) {
    if (!statsPlace.canBack || keyTaken(e) || e.isComposing) return;
    const esc = e.key === 'Escape' && !e.altKey && !e.ctrlKey && !!statsPlace.sub;
    const altLeft = e.key === 'ArrowLeft' && e.altKey && !e.ctrlKey && !e.shiftKey;
    if (!esc && !altLeft) return;
    const t = e.target as HTMLElement | null;
    if (esc && t?.closest('input, textarea, [contenteditable="true"]')) return;
    e.preventDefault();
    if (esc ? statsPlace.up() : statsPlace.back()) scroller?.scrollTo({ top: 0 });
  }
</script>

<svelte:window {onkeydown} />

<div class="stats" bind:clientWidth={width} bind:this={root}>
  <!-- V115-ST26 The header's controls sit in the pages' column: the range and the gear end on its edge. -->
  <header>
    <div class="bar st-col">
      {#if !first && !hidden}
        <!-- V115-ST23 Always there (nothing moves); off while there's nothing to go back to. -->
        <IconButton icon="chevronLeft" label={S.back} hint={sub ? 'Escape or Alt+Left' : 'Alt+Left'} disabled={!statsPlace.canBack} onclick={back} />
      {/if}
      <h1>{S.title}</h1>
      {#if status?.since}<span class="since">{S.keptSince(dayLabel(status.since))}</span>{/if}
      {#if !first && !hidden}
        {#if narrow}
          <Select label={S.page} width="150px" value={statsPlace.page} options={PAGES} onchange={(v) => pick(v as StatsPage)} />
        {:else}
          <Segmented label={S.page} options={PAGES} value={statsPlace.page} onchange={pick} />
        {/if}
      {/if}
      <span class="grow"></span>
      {#if ranged && !first && !hidden}
        <Select label={S.range} width="120px" value={statsPlace.range} options={RANGES} onchange={(v) => (statsPlace.range = v as RangeKey)} />
      {/if}
      <IconButton icon="settings" label={S.settings} onclick={onsettings} />
    </div>
  </header>

  {#if !on && status?.hasData && !hidden}
    <div class="off" role="status">
      <div class="bar st-col">
        <span>{S.offLine}</span>
        <Button small onclick={turnOn}>{S.turnOn}</Button>
      </div>
    </div>
  {/if}

  <div class="scroll" bind:this={scroller}>
    {#if hidden}
      <StreamerCover onshow={() => (shownAnyway = true)} />
    {:else if !status}
      <!-- Reading the status: a blank page for a moment, not a wrong screen. -->
    {:else if first}
      <FirstRun onturnon={turnOn} {onsettings} />
    {:else if sub?.kind === 'channel'}
      {#key sub.key}<ChannelPage key={sub.key} name={sub.name} {nav} {on} />{/key}
    {:else if sub?.kind === 'category'}
      {#key sub.name}<CategoryPage name={sub.name} />{/key}
    {:else if sub?.kind === 'day'}
      {#key sub.day}<DayPage day={sub.day} />{/key}
    {:else if statsPlace.page === 'overview'}
      <Overview since={status.since} />
    {:else if statsPlace.page === 'history'}
      <History />
    {:else if statsPlace.page === 'channels'}
      <Channels />
    {:else if statsPlace.page === 'categories'}
      <Categories />
    {:else if statsPlace.page === 'streams'}
      <Streams {nav} />
    {:else if statsPlace.page === 'chat'}
      <Chat />
    {:else}
      <Milestones />
    {/if}
  </div>
</div>

<style>
  .stats {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  /* V115-ST26 Header and off line reserve the scrollbar's gutter as the pages do, so their
     column's right edge is the pages' right edge in any window width. */
  header,
  .off {
    padding: 12px var(--st-pad);
    border-bottom: 1px solid var(--border);
    overflow: hidden;
    scrollbar-gutter: stable;
  }
  .bar {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px;
  }
  h1 {
    margin: 0;
    font-size: 1.05rem;
  }
  .since {
    color: var(--dim);
    font-size: 0.82rem;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .grow {
    flex: 1;
  }
  .off {
    padding-block: 8px;
    background: var(--surface);
    color: var(--muted);
    font-size: 0.85rem;
  }
  .off .bar {
    gap: 12px;
  }
  .scroll {
    flex: 1;
    overflow-y: auto;
    padding: 16px var(--st-pad) 40px;
    scrollbar-gutter: stable;
    /* V115-S2 Opaque, so it scrolls on its own layer (HomeView). */
    background: var(--page);
  }
</style>
