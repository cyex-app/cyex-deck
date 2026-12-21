<!-- V114-18 Goals: your creator goals, the hype train and the charity campaign, read-only,
     with a bar each. Off until you add it from the closed panels. Read on open, every minute
     while shown, and when the activity feed says a goal or a hype train moved. -->
<script lang="ts">
  import NeedsSignIn from '../../components/NeedsSignIn.svelte';
  import Card from '../../components/PanelCard.svelte';
  import type { SmGoals } from '../../ipc/bindings/SmGoals';
  import { smIpc } from '../../ipc/streammanager';
  import { everyShown } from '../../lib/awake';
  import { errorText } from '../../lib/errors';
  import { formatDuration, formatNumber } from '../../lib/format';
  import SmProblem from './SmProblem.svelte';
  import { goalName, hypeLeft, missingText, money, percent } from './goalsLogic';
  import { useOwner } from './owner';

  const owner = useOwner();
  const who = $derived(owner.who?.accountId ?? owner.account);

  let data = $state<SmGoals | null>(null);
  let failed = $state('');
  let now = $state(Date.now());

  function load() {
    smIpc
      .goals()
      .then((g) => {
        data = g;
        failed = '';
      })
      .catch((e) => {
        if (!data) failed = errorText(e);
      });
  }

  $effect(() => {
    load();
    // A goal or the train moved: read again (the feed's line carries no totals).
    const off = smIpc.onActivity((a) => (a.kind === 'goal' || a.kind === 'hype') && load());
    return () => void off.then((f) => f());
  });
  $effect(() => everyShown(load, 60_000));
  const hype = $derived(data?.hype?.current ?? null);
  // The clock only runs while a train is shown.
  const trainShown = $derived(hype !== null);
  $effect(() => {
    if (!trainShown) return;
    now = Date.now();
    return everyShown(() => (now = Date.now()), 1000);
  });
  const left = $derived(hype ? hypeLeft(hype.expiresAt, now) : null);
  const empty = $derived(!!data && !data.goals.length && !hype && !data.charity);
</script>

{#snippet bar(done: number, of: number)}
  <div class="bar" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow={percent(done, of)}>
    <span style:width="{percent(done, of)}%"></span>
  </div>
{/snippet}

<Card title="Goals">
  {#if failed}
    <SmProblem text={failed} onretry={load} />
  {:else if data}
    {#each data.goals as g, i (i)}
      <div class="item">
        <div class="top">
          <span class="name" title={g.description}>{g.description || goalName(g.kind)}</span>
          <span class="val">{formatNumber(g.current)} of {formatNumber(g.target)}</span>
        </div>
        {@render bar(g.current, g.target)}
      </div>
    {/each}
    {#if hype}
      <div class="item">
        <div class="top">
          <span class="name">Hype train, level {formatNumber(hype.level)}</span>
          <span class="val">{formatNumber(hype.progress)} of {formatNumber(hype.goal)}{left != null ? ` · ${formatDuration(left)}` : ''}</span>
        </div>
        {@render bar(hype.progress, hype.goal)}
      </div>
    {:else if data.hype && data.hype.bestLevel > 0}
      <p class="note">No hype train now. Best: level {formatNumber(data.hype.bestLevel)}.</p>
    {/if}
    {#if data.charity}
      {@const c = data.charity}
      <div class="item">
        <div class="top">
          <span class="name" title={c.name}>{c.name || 'Charity'}</span>
          <span class="val">{money(c.current, c.currency)} of {money(c.target, c.currency)}</span>
        </div>
        {@render bar(c.current, c.target)}
      </div>
    {/if}
    {#if empty && !data.missing.length}
      <p class="note">No goal, hype train or charity campaign right now.</p>
    {/if}
    {#if data.missing.length}
      <!-- V111-47 The scopes for these were added later; one sign-in again brings them. -->
      <NeedsSignIn kind="helix" account={who} text={missingText(data.missing)} />
    {/if}
  {/if}
</Card>

<style>
  .item {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .top {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    min-width: 0;
    font-size: 0.82rem;
  }
  .name {
    min-width: 0;
    overflow: hidden;
    font-weight: 600;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .val {
    flex: none;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .bar {
    height: 6px;
    border-radius: var(--r-control);
    background: var(--elevated);
    overflow: hidden;
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--accent);
  }
</style>
