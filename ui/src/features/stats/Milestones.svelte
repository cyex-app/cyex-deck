<!-- V115-ST12 Milestones. V115-ST22 Grouped (Overall, Channels, Categories) with pictures, each
     group showing its first few with "Show all". Fixed columns: every bar starts at the same x
     and has the same width, values sit right-aligned in tabular figures, so nothing moves when
     a number changes. -->
<script lang="ts">
  import Button from '../../components/Button.svelte';
  import EmptyState from '../../components/EmptyState.svelte';
  import Icon from '../../components/Icon.svelte';
  import type { IconName } from '../../components/icons';
  import { tooltip } from '../../components/tooltip.svelte';
  import { formatDate } from '../../lib/format';
  import { statsIpc, type WatchAbout, type WatchNext } from '../../ipc/stats';
  import CategoryTile from './CategoryTile.svelte';
  import ChannelName from './ChannelName.svelte';
  import { categoryName } from './lists';
  import { lookups } from './lookup.svelte';
  import { byGroup, FIRST, GROUPS, type MilestoneGroup, milestoneTitle, overallLabel, perChannel, progress, progressText, stepText } from './milestones';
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
  const nextChannels = $derived(perChannel(next.channels));

  /** "Show all" per section and group. */
  let all = $state<Record<string, boolean>>({});
  const flip = (id: string) => (all = { ...all, [id]: !all[id] });

  const ICONS: Record<string, IconName> = { all: 'clock', streak: 'history', chatAll: 'chat' };
  const title = (a: WatchAbout) => milestoneTitle(a, a.channel ? lookups.label(a.channel) || UNKNOWN : '');
  const nextCount = (g: MilestoneGroup) => (g === 'channels' ? nextChannels.length : next[g].length);
</script>

{#snippet label(a: WatchAbout)}
  {#if a.channel}
    <ChannelName channel={a.channel} size={24} />
  {:else if a.kind === 'category'}
    <span class="what"><span class="art"><CategoryTile name={a.category} size={18} /></span><span class="cut cap-text clip">{categoryName(a.category)}</span></span>
  {:else}
    <span class="what"><span class="icon" aria-hidden="true"><Icon name={ICONS[a.kind] ?? 'star'} size={14} /></span><span class="cut cap-text clip">{overallLabel(a)}</span></span>
  {/if}
{/snippet}

{#snippet meter(n: WatchNext, first: boolean)}
  <li class="row next" use:tooltip={{ label: title(n.about) }}>
    {#if first}{@render label(n.about)}{:else}<span></span>{/if}
    <span class="track" role="progressbar" aria-label={title(n.about)} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(progress(n))}>
      <span class="fill" style:width="{progress(n)}%"></span>
    </span>
    <span class="num">{progressText(n)}</span>
  </li>
{/snippet}

{#snippet more(id: string, total: number)}
  {#if total > FIRST}
    <div class="more">
      <Button variant="link" onclick={() => flip(id)}>{all[id] ? S.showFewer : S.showAll(total)}</Button>
    </div>
  {/if}
{/snippet}

<div class="page">
  {#if off}
    <div class="empty"><EmptyState icon="star" text={S.milestonesOff} /></div>
  {:else}
    {#if m?.next.length}
      <section>
        <h3>{S.nextUp}</h3>
        {#each GROUPS as g (g.value)}
          {#if nextCount(g.value)}
            {@const id = `next-${g.value}`}
            <h4>{g.label}</h4>
            <ol class="list">
              {#if g.value === 'channels'}
                {#each all[id] ? nextChannels : nextChannels.slice(0, FIRST) as b (b.key)}
                  {#each b.items as n, i (n.id)}{@render meter(n, i === 0)}{/each}
                {/each}
              {:else}
                {#each all[id] ? next[g.value] : next[g.value].slice(0, FIRST) as n (n.id)}{@render meter(n, true)}{/each}
              {/if}
            </ol>
            {@render more(id, nextCount(g.value))}
          {/if}
        {/each}
      </section>
    {/if}

    <section>
      <h3>{S.reached}</h3>
      {#if m && !m.reached.length}
        <EmptyState icon="star" align="start" text={S.noMilestones} />
      {:else}
        {#each GROUPS as g (g.value)}
          {#if reached[g.value].length}
            {@const id = `reached-${g.value}`}
            {@const rows = all[id] ? reached[g.value] : reached[g.value].slice(0, FIRST)}
            <h4>{g.label}</h4>
            <ol class="list">
              {#each rows as r (r.id)}
                <li class="row done" use:tooltip={{ label: title(r.about) }}>
                  {@render label(r.about)}
                  <span class="step">{stepText(r.about)}</span>
                  <span class="num">{formatDate(new Date(r.atMs))}</span>
                </li>
              {/each}
            </ol>
            {@render more(id, reached[g.value].length)}
          {/if}
        {/each}
      {/if}
    </section>
  {/if}
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 24px;
    max-width: 820px;
  }
  h3 {
    margin: 0 0 4px;
    color: var(--muted);
    font-size: 0.85rem;
  }
  h4 {
    margin: 14px 0 4px;
    padding: 0 8px;
    color: var(--dim);
    font-size: 0.78rem;
    font-weight: 600;
  }
  .empty {
    display: flex;
    padding: 40px 0;
  }
  .list {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  /* One column set per section, the same in every group: label | bar | value. */
  .row {
    display: grid;
    align-items: center;
    gap: 16px;
    min-height: 36px;
    padding: 4px 8px;
    border-bottom: 1px solid var(--border);
    font-size: 0.85rem;
  }
  .next {
    grid-template-columns: minmax(0, 1fr) minmax(96px, 200px) 150px;
  }
  .done {
    grid-template-columns: minmax(0, 1fr) 150px 96px;
  }
  .what {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  /* Box art is narrower than a picture: the same 24px slot keeps every label on one line. */
  .art {
    display: inline-flex;
    flex: none;
    justify-content: center;
    width: 24px;
  }

  .icon {
    flex: none;
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    background: var(--neutral-chip);
    border-radius: var(--radius);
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
    border-radius: var(--radius);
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
