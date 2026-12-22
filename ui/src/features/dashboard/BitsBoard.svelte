<!-- V114-21 The Bits leaderboard: the top 100 cheerers of a week, month, year or all time.
     `bits:read`, the broadcaster's own sign-in. A click opens the usercard. -->
<script lang="ts">
  import EmptyState from '../../components/EmptyState.svelte';
  import Loading from '../../components/Loading.svelte';
  import Segmented from '../../components/Segmented.svelte';
  import type { DashBitsPeriod } from '../../ipc/bindings/DashBitsPeriod';
  import type { DashLeader } from '../../ipc/bindings/DashLeader';
  import { chatIpc } from '../../ipc/chat';
  import { dashIpc } from '../../ipc/dashboard';
  import { errorText } from '../../lib/errors';
  import { formatNumber } from '../../lib/format';
  import { toast } from '../../lib/toast.svelte';
  import { useOwner } from '../streammanager/owner';
  import SmBar from '../streammanager/SmBar.svelte';
  import SmProblem from '../streammanager/SmProblem.svelte';
  import { PERIOD_NOTE, PERIODS } from './supporters';
  import { whoName } from '../../lib/who.svelte';

  const owner = useOwner();
  const login = $derived(owner.who?.login ?? '');

  let period = $state<DashBitsPeriod>('month');
  let rows = $state<DashLeader[]>([]);
  let loading = $state(true);
  let failed = $state('');

  /** Only the newest read lands, so a slow old period can't overwrite a newer one. */
  let seq = 0;
  async function load() {
    const mine = ++seq;
    loading = true;
    try {
      const r = await dashIpc.bits(period, owner.account);
      if (mine !== seq) return;
      rows = r;
      failed = '';
    } catch (e) {
      if (mine !== seq) return;
      failed = errorText(e);
      rows = [];
    } finally {
      if (mine === seq) loading = false;
    }
  }
  void load();

  function pick(p: DashBitsPeriod) {
    period = p;
    void load();
  }

  function open(l: DashLeader) {
    chatIpc.openUsercard(login, l.userLogin).catch((e) => toast.error(errorText(e)));
  }

  const name = (l: DashLeader) => whoName(l.userLogin, l.userName);
</script>

<SmBar>
  <div class="filters">
    <Segmented options={PERIODS} value={period} label="Period" onchange={pick} />
    {#if !loading && !failed}<span class="count">{formatNumber(rows.length)} {rows.length === 1 ? 'cheerer' : 'cheerers'}</span>{/if}
  </div>
</SmBar>
{#if loading}
  <Loading rows={6} label="Loading the leaderboard" />
{:else if failed}
  <SmProblem text={failed} onretry={() => void load()} />
{:else if !rows.length}
  <EmptyState icon="bits" text="No Bits in this period." />
{:else}
  <ol>
    {#each rows as l (l.userId)}
      <li>
        <button class="pick" onclick={() => open(l)}>
          <span class="rank">{formatNumber(l.rank)}</span>
          <span class="name">{name(l)}</span>
          <span class="score">{formatNumber(l.score)}</span>
        </button>
      </li>
    {/each}
  </ol>
  {#if period !== 'all'}<p class="note">{PERIOD_NOTE}</p>{/if}
{/if}

<style>
  ol {
    margin: 0;
    padding: 4px;
    list-style: none;
  }
  .pick {
    display: flex;
    align-items: baseline;
    gap: 10px;
    width: 100%;
    padding: 5px 6px;
    background: none;
    border: 0;
    border-radius: var(--r-inner-3);
    color: var(--text);
    text-align: left;
  }
  .pick:hover {
    background: var(--row-hover);
  }
  .rank {
    flex: none;
    width: 3ch;
    color: var(--dim);
    font-size: 0.78rem;
    font-variant-numeric: tabular-nums;
    text-align: right;
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
    font-size: 0.85rem;
  }
  .score {
    flex: none;
    color: var(--muted);
    font-size: 0.82rem;
    font-variant-numeric: tabular-nums;
  }
  .note {
    margin: 0;
    padding: 4px 12px 10px;
    color: var(--dim);
    font-size: 0.75rem;
  }
</style>
