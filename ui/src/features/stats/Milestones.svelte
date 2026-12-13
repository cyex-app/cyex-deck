<!-- V115-ST12 Milestones: reached (newest first) and the five nearest. -->
<script lang="ts">
  import Avatar from '../../components/Avatar.svelte';
  import EmptyState from '../../components/EmptyState.svelte';
  import { formatDate } from '../../lib/format';
  import { statsIpc } from '../../ipc/stats';
  import { progress, progressText } from './milestones';
  import { statsPrefs } from './prefs.svelte';
  import { query } from './query.svelte';
  import { S } from './strings';
  import { statsPlace } from './view.svelte';

  const off = $derived(statsPrefs().milestones === 'off');
  const q = query(() => {
    void statsPlace.rev;
    return statsIpc.milestones();
  });
  const m = $derived(q.data);
</script>

<div class="page">
  {#if off}
    <div class="empty"><EmptyState icon="star" text={S.milestonesOff} /></div>
  {:else}
    <section>
      <h3>{S.reached}</h3>
      {#if m && !m.reached.length}
        <EmptyState icon="star" align="start" text={S.noMilestones} />
      {:else}
        <ol class="list">
          {#each m?.reached ?? [] as r (r.id)}
            <li class="reached">
              {#if r.image}<Avatar src={r.image} name={r.title} size={24} />{:else}<span class="dot" aria-hidden="true"></span>{/if}
              <span class="title">{r.title}</span>
              <span class="date">{formatDate(new Date(r.atMs))}</span>
            </li>
          {/each}
        </ol>
      {/if}
    </section>

    {#if m?.next.length}
      <section>
        <h3>{S.nextUp}</h3>
        <ol class="list">
          {#each m.next as n (n.id)}
            <li class="next">
              <span class="title">{n.title}</span>
              <span class="track" role="progressbar" aria-label={n.title} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(progress(n))}>
                <span class="fill" style:width="{progress(n)}%"></span>
              </span>
              <span class="have">{progressText(n)}</span>
            </li>
          {/each}
        </ol>
      </section>
    {/if}
  {/if}
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 22px;
    max-width: 760px;
  }
  h3 {
    margin: 0 0 8px;
    color: var(--muted);
    font-size: 0.85rem;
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
  li {
    display: grid;
    align-items: center;
    gap: 12px;
    min-height: 36px;
    padding: 4px 8px;
    border-bottom: 1px solid var(--border);
    font-size: 0.85rem;
  }
  .reached {
    grid-template-columns: 24px minmax(0, 1fr) auto;
  }
  .next {
    grid-template-columns: minmax(0, 1fr) minmax(80px, 160px) auto;
  }
  .dot {
    justify-self: center;
    width: 8px;
    height: 8px;
    background: var(--neutral-chip);
    border-radius: 50%;
  }
  .title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .date,
  .have {
    color: var(--muted);
    font-variant-numeric: tabular-nums;
    text-align: right;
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
</style>
