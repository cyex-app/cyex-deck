<!-- V115-ST12 Milestones. V115-ST22 Grouped (Overall, Channels, Categories) with pictures, each
     list showing its first few with "Show all". Fixed columns: every bar starts at the same x
     and has the same width, values sit right-aligned in tabular figures, so nothing moves when
     a number changes. V115-ST27 Each group folds (remembered per list), and Channels splits into
     Watch time and Messages so a column means one thing all the way down. -->
<script lang="ts">
  import Button from '../../components/Button.svelte';
  import EmptyState from '../../components/EmptyState.svelte';
  import Icon from '../../components/Icon.svelte';
  import type { IconName } from '../../components/icons';
  import { tooltip } from '../../components/tooltip.svelte';
  import { formatDate } from '../../lib/format';
  import { statsIpc, type WatchAbout, type WatchMilestone, type WatchNext } from '../../ipc/stats';
  import CategoryTile from './CategoryTile.svelte';
  import ChannelName from './ChannelName.svelte';
  import { categoryName } from './lists';
  import { lookups } from './lookup.svelte';
  import {
    byGroup,
    FIRST,
    GROUPS,
    groupHead,
    groupLists,
    type MilestoneList,
    milestoneTitle,
    overallLabel,
    progress,
    progressText,
    readFolded,
    saveFolded,
    stepText,
    toggleFolded,
  } from './milestones';
  import { statsPrefs } from './prefs.svelte';
  import { query } from './query.svelte';
  import { S } from './strings';
  import { statsPlace } from './view.svelte';
  import { UNKNOWN } from './who';

  const off = $derived(statsPrefs().milestones === 'off');
  const q = query(() => {
    void statsPlace.rev;
    return statsIpc.milestones();
  });
  const m = $derived(q.data);
  const next = $derived(byGroup(m?.next ?? []));
  const reached = $derived(byGroup(m?.reached ?? []));

  /** V115-ST27 Folded groups per list (`next:channels`), remembered on this PC. */
  let folded = $state(readFolded());
  function fold(id: string) {
    folded = toggleFolded(folded, id);
    saveFolded(folded);
  }
  const uid = $props.id();
  const count = <T,>(lists: MilestoneList<T>[]) => lists.reduce((n, l) => n + l.items.length, 0);

  /** "Show all" per section and group. */
  let all = $state<Record<string, boolean>>({});
  const flip = (id: string) => (all = { ...all, [id]: !all[id] });

  const ICONS: Record<string, IconName> = { all: 'clock', streak: 'history', chatAll: 'chat' };
  const title = (a: WatchAbout) => milestoneTitle(a, a.channel ? lookups.label(a.channel) || UNKNOWN : '');
</script>

{#snippet label(a: WatchAbout)}
  {#if a.channel}
    <ChannelName channel={a.channel} size={24} />
  {:else if a.kind === 'category'}
    <span class="what"><span class="st-art"><CategoryTile name={a.category} size={18} /></span><span class="cut cap-text clip">{categoryName(a.category)}</span></span>
  {:else}
    <span class="what"><span class="icon" aria-hidden="true"><Icon name={ICONS[a.kind] ?? 'star'} size={14} /></span><span class="cut cap-text clip">{overallLabel(a)}</span></span>
  {/if}
{/snippet}

{#snippet more(id: string, total: number)}
  {#if total > FIRST}
    <div class="more">
      <Button variant="link" onclick={() => flip(id)}>{all[id] ? S.showFewer : S.showAll(total)}</Button>
    </div>
  {/if}
{/snippet}

<!-- V115-ST27 A group's head folds and opens it; folded, it says how many it holds. No motion:
     the lists below move, no width changes. -->
{#snippet head(id: string, name: string, total: number, open: boolean)}
  <h4 class="head">
    <button class="fold" aria-expanded={open} aria-controls="{uid}-{id}" onclick={() => fold(id)}>
      <Icon name={open ? 'chevronDown' : 'chevronRight'} size={14} />
      <span>{groupHead(name, total, !open)}</span>
    </button>
  </h4>
{/snippet}

{#snippet nextGroup(id: string, name: string, lists: MilestoneList<WatchNext>[])}
  {@const open = !folded.includes(id)}
  {@render head(id, name, count(lists), open)}
  {#if open}
    <div id="{uid}-{id}">
      {#each lists as l (l.key)}
        {@const more_id = `${id}:${l.key}`}
        {#if l.label}<h5 class="kind">{l.label}</h5>{/if}
        <ol class="st-list">
          {#each all[more_id] ? l.items : l.items.slice(0, FIRST) as n (n.id)}
            <li class="row next" use:tooltip={{ label: title(n.about) }}>
              {@render label(n.about)}
              <span class="track" role="progressbar" aria-label={title(n.about)} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(progress(n))}>
                <span class="fill" style:width="{progress(n)}%"></span>
              </span>
              <span class="num">{progressText(n)}</span>
            </li>
          {/each}
        </ol>
        {@render more(more_id, l.items.length)}
      {/each}
    </div>
  {/if}
{/snippet}

{#snippet reachedGroup(id: string, name: string, lists: MilestoneList<WatchMilestone>[])}
  {@const open = !folded.includes(id)}
  {@render head(id, name, count(lists), open)}
  {#if open}
    <div id="{uid}-{id}">
      {#each lists as l (l.key)}
        {@const more_id = `${id}:${l.key}`}
        {#if l.label}<h5 class="kind">{l.label}</h5>{/if}
        <ol class="st-list">
          {#each all[more_id] ? l.items : l.items.slice(0, FIRST) as r (r.id)}
            <li class="row done" use:tooltip={{ label: title(r.about) }}>
              {@render label(r.about)}
              <span class="step">{stepText(r.about)}</span>
              <span class="num">{formatDate(new Date(r.atMs))}</span>
            </li>
          {/each}
        </ol>
        {@render more(more_id, l.items.length)}
      {/each}
    </div>
  {/if}
{/snippet}

<div class="st-page st-col">
  {#if off}
    <div class="st-empty"><EmptyState icon="star" text={S.milestonesOff} /></div>
  {:else}
    {#if m?.next.length}
      <section>
        <h3 class="st-h">{S.nextUp}</h3>
        {#each GROUPS as g (g.value)}
          {@const lists = groupLists(next[g.value], g.value, true)}
          {#if lists.length}{@render nextGroup(`next:${g.value}`, g.label, lists)}{/if}
        {/each}
      </section>
    {/if}

    <section>
      <h3 class="st-h">{S.reached}</h3>
      {#if m && !m.reached.length}
        <EmptyState icon="star" align="start" text={S.noMilestones} />
      {:else}
        {#each GROUPS as g (g.value)}
          {@const lists = groupLists(reached[g.value], g.value, false)}
          {#if lists.length}{@render reachedGroup(`reached:${g.value}`, g.label, lists)}{/if}
        {/each}
      {/if}
    </section>
  {/if}
</div>

<style>
  /* V115-ST26 Layout from layout.css: label takes the slack, bar and values on the column's edge. */
  /* V115-ST27 A group's head: the whole row folds it. */
  .head {
    margin: 10px 0 2px;
  }
  .fold {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    min-height: 28px;
    padding: 0 var(--st-row-pad);
    background: none;
    border: none;
    border-radius: var(--r-control);
    color: var(--muted);
    font: inherit;
    font-size: 0.8rem;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    text-align: left;
  }
  .fold:hover {
    background: var(--row-hover);
    color: var(--text);
  }
  .fold:focus-visible {
    outline-offset: -2px;
  }
  /* A kind inside Channels: under the head's text (past the 14 px chevron and its gap). */
  .kind {
    margin: 6px 0 2px;
    padding: 0 var(--st-row-pad) 0 calc(var(--st-row-pad) + 20px);
    color: var(--dim);
    font-size: 0.75rem;
    font-weight: 600;
  }
  /* One column set per section, the same in every group: label | bar | value. */
  .row {
    display: grid;
    align-items: center;
    gap: 16px;
    min-height: var(--st-row);
    padding: 4px var(--st-row-pad);
    border-bottom: 1px solid var(--border);
    font-size: 0.85rem;
  }
  .next {
    grid-template-columns: minmax(0, 1fr) minmax(96px, 240px) 150px;
  }
  .done {
    grid-template-columns: minmax(0, 1fr) 150px var(--st-date);
  }
  .what {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  /* Box art is narrower than a picture: the shared slot (`.st-art`) keeps every label on one line. */
  .icon {
    flex: none;
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    background: var(--neutral-chip);
    border-radius: var(--r-inner-3);
    color: var(--muted);
  }
  .cut {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .track {
    height: 6px;
    background: var(--neutral-chip);
    border-radius: var(--r-hair-3);
    overflow: hidden;
  }
  .fill {
    display: block;
    height: 100%;
    background: var(--accent-line);
  }
  .step {
    color: var(--muted);
    white-space: nowrap;
  }
  .num {
    color: var(--muted);
    font-variant-numeric: tabular-nums;
    text-align: right;
    white-space: nowrap;
  }
  .more {
    padding: 4px 8px 0;
  }
</style>
