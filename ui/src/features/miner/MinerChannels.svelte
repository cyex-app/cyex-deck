<!-- The miner's channels (1.31, 1.33, 1.44, W3, V114-47, V114-50): a table of your list (drag to
     reorder, in the order the miner takes them) or your follows (skip the ones you don't want),
     with stars, points, session gain, time watched and streaks, and drops still being earned.
     V116-07 The two tabs only show; whether follows are mined is Use my follows (Watch priority). -->
<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { uniqueKeys } from '../../lib/keys';
  import Button from '../../components/Button.svelte';
  import ConfirmCallout from '../../components/ConfirmCallout.svelte';
  import DragList from '../../components/DragList.svelte';
  import EmptyState from '../../components/EmptyState.svelte';
  import IconButton from '../../components/IconButton.svelte';
  import Icon from '../../components/Icon.svelte';
  import Segmented from '../../components/Segmented.svelte';
  import { hideTip, tooltip } from '../../components/tooltip.svelte';
  import type { ChannelInfo } from '../../ipc/bindings/ChannelInfo';
  import type { MinedChannel } from '../../ipc/bindings/MinedChannel';
  import type { TabChannel } from '../../ipc/bindings/TabChannel';
  import { minerIpc } from '../../ipc/miner';
  import { errorText } from '../../lib/errors';
  import { formatNumber } from '../../lib/format';
  import { nudge } from '../../lib/order';
  import { settings } from '../../lib/settings.svelte';
  import { gate } from '../../lib/gate.svelte';
  import { toast } from '../../lib/toast.svelte';
  import ChannelPicker from '../tabs/ChannelPicker.svelte';
  import {
    ALL_KEY,
    LOCK_KEY,
    VIEW_KEY,
    cut,
    nextSort,
    readFlag,
    readSort,
    readView,
    sortRows,
    sortValue,
    writeFlag,
    writeSort,
    writeView,
    type MinerTab,
    type SortKey,
    type SortState,
  } from './channelSort';
  import MinerBadges from './MinerBadges.svelte';
  import { miner } from './miner.svelte';
  import MinerRow from './MinerRow.svelte';
  import { whoName } from '../../lib/who.svelte';
  import { listIgnored, usesFollows } from './watchRules';

  const TABS: { value: MinerTab; label: string }[] = [
    { value: 'list', label: 'Your list' },
    { value: 'follows', label: 'Your follows' },
  ];
  const COLUMNS: { key: SortKey; label: string }[] = [
    { key: 'points', label: 'Points' },
    { key: 'session', label: 'Session' },
    { key: 'watched', label: 'Watched' },
    { key: 'streak', label: 'Streak' },
  ];

  const s = $derived(settings.v.miner);
  const idle = $derived(!miner.status?.running);
  // V110-U68 Channels watched only for a badge (outside the list), if Rust sends them.
  type Helper = MinedChannel & { helperFor?: string | null };
  const helpers = $derived(((miner.status?.channels ?? []) as Helper[]).filter((c) => c.helperFor));
  const dropKeys = $derived(uniqueKeys(miner.status?.drops ?? [], (d) => d.name + d.game));
  // V107-R8 While off, what the view's own lookup found.
  // V117-11 Running, skipped follows aren't in the status: their looked-up rows fill in.
  const info = $derived.by(() => {
    if (idle) return miner.peeked;
    const m = new Map((miner.status?.channels ?? []).map((c) => [c.id, c]));
    for (const c of s.skip) {
      const p = miner.peeked.get(c.id);
      if (p && !m.has(c.id)) m.set(c.id, p);
    }
    return m;
  });
  // V107-R8b Runs again when a channel is added: Rust looks up just the new ones.
  const listed = $derived([...s.starred, ...s.channels, ...s.skip].map((c) => c.id).join());
  $effect(() => {
    void listed;
    untrack(() => void miner.peek());
  });
  const starIds = $derived(new Set(s.starred.map((c) => c.id)));
  const skipIds = $derived(new Set(s.skip.map((c) => c.id)));
  const listIds = $derived(new Set(s.channels.map((c) => c.id)));
  const mineFollows = $derived(usesFollows(s.source));
  // V116-07 What the tabs show; the source is a setting of its own. First visit: the follows
  // tab for those who mine only their follows.
  let tab = $state<MinerTab>(readView(VIEW_KEY, untrack(() => (s.source === 'follows' ? 'follows' : 'list'))));
  function pickTab(t: MinerTab) {
    tab = t;
    writeView(VIEW_KEY, t);
  }
  // The follows the miner has (rows with a place, so not starred extras), minus skipped ones and,
  // with your list first, the ones on it.
  const follows = $derived(
    !mineFollows
      ? []
      : ((miner.status?.channels ?? []) as Helper[])
          .filter((c) => !c.helperFor && c.place != null && !skipIds.has(c.id) && !(s.source === 'listAndFollows' && listIds.has(c.id)))
          .map((c): TabChannel => ({ id: c.id, login: c.login, name: c.name })),
  );
  let allSkipped = $state(false);
  const skipRows = $derived(cut(s.skip, allSkipped));

  // V114-50 View-only state, remembered between visits.
  let sort = $state<SortState | null>(readSort());
  let showAll = $state(readFlag(ALL_KEY));
  let locked = $state(readFlag(LOCK_KEY));

  interface Row {
    c: TabChannel;
    /** A starred channel that isn't in the list: shown on top, no place. */
    extra: boolean;
    /** From 1; null for an extra. */
    place: number | null;
  }
  const base = $derived(tab === 'list' ? s.channels : follows);
  const baseIds = $derived(new Set(base.map((c) => c.id)));
  // V116-07 Starred channels outside the list lead the list tab; the follows tab shows follows only.
  const extras = $derived(
    tab !== 'list' ? [] : s.starred.filter((c) => !baseIds.has(c.id) && !skipIds.has(c.id)).map((c): Row => ({ c, extra: true, place: null })),
  );
  const own = $derived(base.map((c, i): Row => ({ c, extra: false, place: tab === 'list' ? i + 1 : (info.get(c.id)?.place ?? null) })));
  const value = (r: Row, k: SortKey) => sortValue(info.get(r.c.id), k);
  // Sorted, the extras take their place among the rest; otherwise they stay on top.
  const sorted = $derived(sort ? sortRows([...extras, ...own], value, sort) : null);
  const cutRows = $derived(sorted ? cut(sorted, showAll) : cut(own, showAll));
  const topRows = $derived(sorted ? [] : extras);
  const total = $derived(sorted ? sorted.length : own.length);
  /** The list rows drawn (unsorted list mode), in the list's own order. */
  const dragRows = $derived(!sorted && tab === 'list' ? cutRows.shown.map((r) => r.c) : []);
  const gripOf = (r: Row): 'on' | 'off' | 'none' =>
    tab !== 'list' || r.extra ? 'none' : sorted ? 'off' : locked ? 'none' : 'on';
  const starsLive = $derived(s.starred.filter((c) => info.get(c.id)?.live).length);

  let text = $state('');
  let picked = $state<ChannelInfo | null>(null);
  let box = $state<HTMLElement>();
  let addRow = $state<HTMLElement>();

  const strip = (c: { id: string; login: string; name: string }): TabChannel => ({
    id: c.id,
    login: c.login,
    name: c.name,
  });

  async function add() {
    if (!picked) return;
    const c = strip(picked);
    try {
      if (!(await minerIpc.add(c))) toast.info(`${whoName(c.login, c.name)} is on the list already.`);
    } catch (e) {
      // Kept in the box to try again.
      return gate.fail(e);
    }
    text = '';
    picked = null;
  }

  async function setStar(c: TabChannel, on: boolean) {
    try {
      await minerIpc.star(strip(c), on);
    } catch (e) {
      toast.error(errorText(e));
    }
  }

  /** V114-47/53 Its star and its own switches go with it. The patch is a merge patch: null
   *  takes the key out, leaving it out would keep it. */
  function remove(id: string) {
    void settings.patch('miner', {
      channels: s.channels.filter((c) => c.id !== id),
      starred: s.starred.filter((c) => c.id !== id),
      ...(id in s.overrides ? { overrides: { [id]: null } as never } : {}),
    });
  }

  /** V116-06 In Rust, on the file as it is: a full list says so instead of dropping the skip. */
  async function skip(c: TabChannel, on: boolean) {
    try {
      await minerIpc.skip(strip(c), on);
    } catch (e) {
      toast.error(errorText(e));
    }
  }

  /** V105-14 The shown part of the list dragged into a new order; the rest stays after it. */
  function reorder(next: TabChannel[]) {
    void settings.patch('miner', { channels: [...next, ...s.channels.slice(next.length)] });
  }

  /** V114-50 Up / Down on a grip: moves the row and saves at once; the focus stays on its grip. */
  async function move(c: TabChannel, dir: -1 | 1) {
    const moved = nudge(dragRows, (x) => x.id, c.id, dir);
    if (!moved) return;
    hideTip();
    reorder(moved.items);
    await tick();
    box?.querySelector<HTMLElement>(`[data-channel-id="${CSS.escape(c.id)}"] [data-drag-handle]`)?.focus();
    hideTip();
  }

  function sortBy(key: SortKey) {
    sort = nextSort(sort, key);
    writeSort(sort);
  }
  function listOrder() {
    sort = null;
    writeSort(null);
  }
  const sortOf = (key: SortKey) => (sort?.key === key ? (sort.dir === 'desc' ? 'descending' : 'ascending') : 'none');

  // V114-50 The remove bubble lives here, not in the row: a status update redraws rows, not it.
  let removing = $state<{ c: TabChannel; anchor: HTMLElement } | null>(null);
  function askRemove(c: TabChannel, anchor: HTMLElement) {
    if (!removing) removing = { c, anchor };
  }
  function closeBubble() {
    const a = removing?.anchor;
    removing = null;
    a?.focus({ preventScroll: true });
  }
  function confirmRemove() {
    const r = removing;
    if (!r) return;
    removing = null;
    remove(r.c.id);
    // The row is going; the focus stays in the table.
    void tick().then(() => box?.focus({ preventScroll: true }));
  }
  $effect(() => {
    // The row went (removed elsewhere): its bubble goes too.
    void base;
    if (removing && !removing.anchor.isConnected) untrack(() => (removing = null));
  });

  // Sorted rows move as the numbers change; the focus follows its element, not the place.
  let held: HTMLElement | null = null;
  $effect.pre(() => {
    void sorted;
    const a = document.activeElement;
    held = a instanceof HTMLElement && box?.contains(a) && a !== box ? a : null;
  });
  $effect(() => {
    void sorted;
    const h = held;
    if (h && h.isConnected && document.activeElement !== h) h.focus({ preventScroll: true });
  });
</script>

{#snippet header(listMode: boolean)}
  <div class="head" role="row">
    <span class="h-grip">
      {#if listMode}
        <IconButton
          icon={locked ? 'lock' : 'lockOpen'}
          label={locked ? 'Unlock the order' : 'Lock the order'}
          hint={locked ? 'Shows the grips again.' : 'Hides the grips, so a row can’t be dragged by mistake.'}
          size={14}
          active={locked}
          toggle
          onclick={() => {
            locked = !locked;
            writeFlag(LOCK_KEY, locked);
          }}
        />
      {/if}
    </span>
    <span class="h-place" role="columnheader">
      {#if sort}
        <button class="h" type="button" aria-label="Back to list order" use:tooltip={'Back to list order'} onclick={listOrder}>#</button>
      {:else}#{/if}
    </span>
    <span class="h-who" role="columnheader">
      <button class="h" type="button" class:on={!sort} aria-label="Channel, list order" use:tooltip={'List order'} onclick={listOrder}>Channel</button>
    </span>
    {#each COLUMNS as col (col.key)}
      <span class="h-{col.key} h-num" role="columnheader" aria-sort={sortOf(col.key)}>
        <button class="h" type="button" class:on={sort?.key === col.key} onclick={() => sortBy(col.key)}>
          {col.label}
          <span class="arrow">{#if sort?.key === col.key}<Icon name={sort.dir === 'desc' ? 'arrowDown' : 'arrowUp'} size={11} />{/if}</span>
        </button>
      </span>
    {/each}
    <span></span><span></span><span></span>
  </div>
{/snippet}

{#snippet rowOf(r: Row)}
  <MinerRow
    channel={r.c}
    info={info.get(r.c.id)}
    idle={idle && !info.has(r.c.id)}
    starred={starIds.has(r.c.id)}
    place={r.place}
    grip={gripOf(r)}
    onstar={(on) => void setStar(r.c, on)}
    onnudge={(dir) => void move(r.c, dir)}
    onremove={tab === 'list' && !r.extra ? (b) => askRemove(r.c, b) : undefined}
    onskip={tab === 'follows' && !r.extra ? (on) => void skip(r.c, on) : undefined}
  />
{/snippet}

<div class="channels">
  <MinerBadges />

  <div class="top">
    <Segmented label="Show" options={TABS} value={tab} onchange={pickTab} />
  </div>
  {#if starsLive > 2}
    <p class="hint">More than 2 starred channels are live. The first two in the list get the slots.</p>
  {/if}

  {#if tab === 'list'}
    <h2>Your list <span class="count">{s.channels.length}</span></h2>
    {#if listIgnored(s.source, s.channels.length)}
      <p class="hint">Only your follows are mined now, not this list. Watch priority can mine both.</p>
    {/if}
    <div class="add" bind:this={addRow}>
      <!-- V108-F12 (S3-01) Esc closes the suggestions. V116-23 They float, so the table below never moves. -->
      <div class="picker" role="presentation" onkeydown={(e) => { if (e.key === 'Escape' && text) { e.stopPropagation(); text = ''; } }}><ChannelPicker float row={addRow} bind:text bind:picked onsubmit={() => void add()} /></div>
      <Button disabled={!picked} onclick={() => void add()}>Add</Button>
    </div>
  {:else}
    <h2>Your follows <span class="count">{follows.length}</span></h2>
  {/if}

  {#if total || extras.length}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div class="tbl table" bind:this={box} tabindex="-1" role="table" aria-label="Channels">
      {@render header(tab === 'list')}
      {#each topRows as r (r.c.id)}{@render rowOf(r)}{/each}
      {#if sorted}
        {#each cutRows.shown as r (r.c.id)}{@render rowOf(r)}{/each}
      {:else if tab === 'list'}
        <DragList key="miner" items={dragRows} id={(c) => c.id} label={(c) => whoName(c.login, c.name)} onmove={reorder} handle>
          {#snippet row(c, i)}{@render rowOf({ c, extra: false, place: i + 1 })}{/snippet}
        </DragList>
      {:else}
        {#each cutRows.shown as r (r.c.id)}{@render rowOf(r)}{/each}
      {/if}
    </div>
    {#if cutRows.hidden || (showAll && total > 20)}
      <div class="more">
        <Button
          small
          variant="ghost"
          onclick={() => {
            showAll = !showAll;
            writeFlag(ALL_KEY, showAll);
          }}>{showAll ? 'Show fewer' : `Show all ${formatNumber(total)} channels`}</Button
        >
      </div>
    {/if}
  {:else if tab === 'list'}
    <div class="none"><EmptyState icon="users" text="Add channels here, or with “Add to the miner” when adding a tab." /></div>
  {:else if !mineFollows}
    <!-- V116-07 Follows aren't mined: say so and offer the switch. Skipped ones stay below. -->
    <div class="none">
      <EmptyState icon="heart" text="Your follows aren’t mined. Only your list is.">
        <Button small onclick={() => void settings.patch('miner', { source: 'listAndFollows' })}>Use my follows</Button>
      </EmptyState>
    </div>
  {:else}
    <div class="none"><EmptyState icon="heart" text={miner.status?.running ? 'Loading your follows…' : 'Your follows show once the miner runs.'} /></div>
  {/if}

  {#if tab === 'follows' && s.skip.length}
    <h2>Skipped <span class="count">{formatNumber(s.skip.length)}</span></h2>
    <div class="tbl">
      {#each skipRows.shown as c (c.id)}
        <MinerRow
          channel={c}
          info={info.get(c.id)}
          idle={idle && !info.has(c.id)}
          starred={false}
          skipped
          onskip={(on) => void skip(c, on)}
        />
      {/each}
    </div>
    {#if skipRows.hidden || (allSkipped && s.skip.length > 20)}
      <div class="more">
        <Button small variant="ghost" onclick={() => (allSkipped = !allSkipped)}>{allSkipped ? 'Show fewer' : `Show all ${formatNumber(s.skip.length)} skipped`}</Button>
      </div>
    {/if}
  {/if}

  {#if helpers.length}
    <h2>For badges <span class="count">{helpers.length}</span></h2>
    <div class="tbl">
      {#each helpers as c (c.id)}
        <MinerRow channel={strip(c)} info={c} starred={false} helper />
      {/each}
    </div>
  {/if}

  {#if miner.status?.drops.length}
    <h2>Drops in progress</h2>
    {#each miner.status.drops as d, i (dropKeys[i])}
      <div class="drop">
        <span class="drop-name">{d.name}{#if d.game}<span class="game">{` · ${d.game}`}</span>{/if}</span>
        <span class="bar"><span style:width="{Math.min(100, (d.minutes / Math.max(1, d.required)) * 100)}%"></span></span>
        <span class="mins">{formatNumber(d.minutes)} / {formatNumber(d.required)}m</span>
      </div>
    {/each}
  {/if}
</div>

{#if removing}
  <ConfirmCallout anchor={removing.anchor} label={`Remove ${whoName(removing.c.login, removing.c.name)}?`} onconfirm={confirmRemove} ondismiss={closeBubble} />
{/if}

<style>
  .channels {
    container: miner / inline-size;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  /* V114-50 One set of columns for the header and every row; narrow, Watched and Streak go
     first, then Session. */
  .tbl {
    --cols: 30px 24px minmax(0, 1fr) 76px 64px 56px 44px 30px 30px 30px;
    display: flex;
    flex-direction: column;
    outline: none;
  }
  @container miner (max-width: 640px) {
    .tbl {
      --cols: 30px 24px minmax(0, 1fr) 76px 64px 30px 30px 30px;
    }
    /* :global, as the class is put together from the column's key. */
    .head :global(.h-watched),
    .head :global(.h-streak) {
      display: none;
    }
  }
  @container miner (max-width: 540px) {
    .tbl {
      --cols: 30px 24px minmax(0, 1fr) 76px 30px 30px 30px;
    }
    .head :global(.h-session) {
      display: none;
    }
  }
  .head {
    display: grid;
    grid-template-columns: var(--cols);
    align-items: center;
    column-gap: 8px;
    padding: 0 8px;
    border-bottom: 1px solid var(--border);
    color: var(--dim);
    font-size: 0.75rem;
    font-weight: 600;
  }
  .h-grip {
    display: flex;
  }
  .h-place {
    text-align: right;
  }
  .h-num {
    display: flex;
    justify-content: flex-end;
  }
  /* The sort arrow sits before the label, so the label ends where the numbers end. */
  .h-num .h {
    flex-direction: row-reverse;
  }
  .h {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    padding: 4px 0;
    background: none;
    border: 0;
    border-radius: var(--r-hair-3);
    color: inherit;
    font: inherit;
    white-space: nowrap;
  }
  .h:hover,
  .h.on {
    color: var(--text);
  }
  .arrow {
    display: inline-flex;
    width: 11px;
  }
  .hint {
    margin: 0 0 4px;
    color: var(--dim);
    font-size: 0.82rem;
  }
  .more {
    display: flex;
    margin-top: 4px;
  }
  .top {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px 14px;
    margin-bottom: 6px;
  }
  .none {
    display: flex;
    padding: 20px 0;
  }
  h2 {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 16px 0 6px;
    font-size: 0.85rem;
    font-weight: 700;
    color: var(--muted);
  }
  .count {
    color: var(--dim);
    font-weight: 600;
  }
  .add {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    margin-bottom: 6px;
  }
  /* V114-54 As tall as the field beside it. */
  .add :global(.btn) {
    height: 30px;
  }
  .picker {
    flex: 0 1 380px;
    min-width: 0;
  }
  .drop {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 160px auto;
    align-items: center;
    gap: 10px;
    padding: 4px 8px;
    font-size: 0.82rem;
  }
  .drop-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .game {
    color: var(--dim);
  }
  .bar {
    height: 6px;
    background: var(--surface);
    border-radius: var(--r-hair-3);
    overflow: hidden;
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--accent-line);
  }
  /* v1.07 T4: a fixed width, so every bar starts in the same place. */
  .mins {
    min-width: 11ch;
    text-align: right;
    color: var(--dim);
    font-variant-numeric: tabular-nums;
  }
</style>
