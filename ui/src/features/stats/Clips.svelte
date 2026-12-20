<!-- V115-ST10 Clips watched: title, channel, category, length, times watched, last watched. A row
     plays the clip in the channel's tab. -->
<script lang="ts">
  import EmptyState from '../../components/EmptyState.svelte';
  import Loading from '../../components/Loading.svelte';
  import WindowedGrid from '../../components/WindowedGrid.svelte';
  import { formatDate, formatLength } from '../../lib/format';
  import { statsIpc, type WatchClipRow } from '../../ipc/stats';
  import { plural } from './format';
  import { categoryName } from './lists';
  import { query } from './query.svelte';
  import { playClip, type StatsNav } from './resume';
  import { S } from './strings';
  import { statsPlace } from './view.svelte';
  import { channelLabel } from './who';

  interface Props {
    nav: StatsNav;
  }

  let { nav }: Props = $props();

  const q = query(() => {
    void statsPlace.rev;
    return statsIpc.clips({ kind: 'all' });
  });
  const rows = $derived(q.data ?? []);
  const bySlug = (c: WatchClipRow) => c.slug;
</script>

{#if !q.data}
  <Loading rows={6} />
{:else if !rows.length}
  <div class="st-empty"><EmptyState icon="film" text={S.noClips} /></div>
{:else}
  <WindowedGrid items={rows} key={bySlug} estimate={37} memo="stats-clips">
    {#snippet item(c)}
      <button class="row" onclick={() => void playClip(nav, c.channelLogin, c.channelName, c.slug)}>
        <span class="title cap-text clip">{c.title}</span>
        <span class="who cap-text clip">{channelLabel({ key: '', login: c.channelLogin, name: c.channelName })}</span>
        <span class="cat cap-text clip">{categoryName(c.category)}</span>
        <span class="num">{formatLength(c.lengthS)}</span>
        <span class="num dim">{plural(c.plays, 'time')}</span>
        <span class="num dim">{c.lastMs ? formatDate(new Date(c.lastMs)) : ''}</span>
      </button>
    {/snippet}
  </WindowedGrid>
{/if}

<style>
  /* V115-ST26 Sizes from layout.css; numbers end on the column's edge. */
  .row {
    display: grid;
    grid-template-columns: minmax(0, 2fr) minmax(0, 1fr) minmax(0, 1fr) 56px var(--st-num) var(--st-date);
    align-items: center;
    gap: 12px;
    width: 100%;
    min-height: var(--st-row);
    padding: 0 var(--st-row-pad);
    background: none;
    border: none;
    border-bottom: 1px solid var(--border);
    border-radius: 0;
    color: var(--text);
    font: inherit;
    font-size: 0.85rem;
    text-align: left;
  }
  .row:hover {
    background: var(--row-hover);
  }
  .row:focus-visible {
    outline-offset: -2px;
  }
  .title,
  .who,
  .cat {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .cat,
  .dim {
    color: var(--muted);
  }
  .num {
    font-variant-numeric: tabular-nums;
    text-align: right;
    white-space: nowrap;
  }
  /* Keep the data columns aligned with the headings. */
  :global([data-corners='rounded']) .row {
    width: calc(100% - 8px);
    margin-inline: 4px;
    padding-inline: calc(var(--st-row-pad) - 4px);
    border-radius: var(--r-inner);
  }
</style>
