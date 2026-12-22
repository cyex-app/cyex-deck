<!-- V114-21 Subscribers: name, tier, and who gifted it. Search and sort work on what is
     loaded (highest tier first, then A–Z); "Load more" adds the next 100. A click opens the
     usercard. `channel:read:subscriptions`, the broadcaster's own sign-in. -->
<script lang="ts">
  import Avatar from '../../components/Avatar.svelte';
  import Checkbox from '../../components/Checkbox.svelte';
  import EmptyState from '../../components/EmptyState.svelte';
  import SearchField from '../../components/SearchField.svelte';
  import SortControl from '../../components/SortControl.svelte';
  import type { DashSub } from '../../ipc/bindings/DashSub';
  import { chatIpc } from '../../ipc/chat';
  import { dashIpc } from '../../ipc/dashboard';
  import { errorText } from '../../lib/errors';
  import { formatNumber } from '../../lib/format';
  import { PagedList } from '../../lib/paged.svelte';
  import { toast } from '../../lib/toast.svelte';
  import LoadMore from '../streammanager/LoadMore.svelte';
  import Loading from '../../components/Loading.svelte';
  import { useOwner } from '../streammanager/owner';
  import SmBar from '../streammanager/SmBar.svelte';
  import SmProblem from '../streammanager/SmProblem.svelte';
  import { giftLine, shownSubs, SUB_SORTS, type SubSort, subName, tierLabel } from './supporters';
  import { whoName } from '../../lib/who.svelte';

  const owner = useOwner();
  const login = $derived(owner.who?.login ?? '');

  let query = $state('');
  let sort = $state.raw<NonNullable<SubSort>>({ key: 'tier', desc: true });
  let gifts = $state(false);
  /** The sub points Twitch counts, from the newest page read. */
  let points = $state(0);
  const paged = new PagedList<DashSub>({
    key: (s) => s.userId,
    fetch: async (cursor) => {
      const p = await dashIpc.subs(cursor, owner.account);
      points = p.points;
      return { items: p.subs, next: p.cursor, total: p.total };
    },
  });
  void paged.reload();

  const list = $derived(paged.items);
  const shown = $derived(shownSubs(list, query, sort, gifts));

  function open(s: DashSub) {
    chatIpc.openUsercard(login, s.userLogin).catch((e) => toast.error(errorText(e)));
  }
</script>

<SmBar>
  <SearchField small bind:value={query} placeholder="Search subscribers" />
  <div class="filters">
    <SortControl keys={SUB_SORTS} {sort} label="Sort subscribers" onchange={(s) => (sort = s)} />
    <Checkbox label="Gifts only" checked={gifts} onchange={(on) => (gifts = on)} />
    {#if !paged.failed && !paged.loading}
      <span class="count">{formatNumber(paged.total ?? 0)} {paged.total === 1 ? 'subscriber' : 'subscribers'} · {formatNumber(points)} points</span>
    {/if}
  </div>
</SmBar>
{#if paged.loading && !list.length}
  <Loading rows={6} label="Loading subscribers" />
{:else if paged.failed && !list.length}
  <SmProblem text={paged.failed} onretry={() => void paged.reload()} />
{:else if !list.length}
  <EmptyState icon="star" text="No subscribers yet. Subscriptions come with Affiliate." />
{:else}
  <ul>
    {#each shown as s (s.userId)}
      <li>
        <button class="pick" onclick={() => open(s)}>
          <Avatar src="" name={subName(s)} size={28} />
          <span class="who">
            <span class="name">{whoName(s.userLogin, s.userName)}</span>
            {#if giftLine(s)}<span class="meta">{giftLine(s)}</span>{/if}
          </span>
          <span class="tier">{tierLabel(s.tier)}</span>
        </button>
      </li>
    {/each}
  </ul>
  {#if (query || gifts) && !shown.length}<p class="note pad">No one loaded matches.</p>{/if}
  {#if paged.failed}<p class="bad pad">{paged.failed}</p>{/if}
  {#if paged.next}
    <LoadMore busy={paged.more} note={query || gifts ? `Search covers the ${formatNumber(list.length)} loaded.` : ''} onclick={() => void paged.loadMore()} />
  {/if}
{/if}

<style>
  ul {
    margin: 0;
    padding: 4px;
    list-style: none;
  }
  .pick {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 4px 6px;
    background: none;
    border: 0;
    border-radius: var(--r-inner-3);
    color: var(--text);
    text-align: left;
  }
  .pick:hover {
    background: var(--row-hover);
  }
  .who {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .name,
  .meta {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .name {
    font-weight: 600;
    font-size: 0.85rem;
  }
  .meta {
    color: var(--dim);
    font-size: 0.75rem;
  }
  .tier {
    flex: none;
    color: var(--muted);
    font-size: 0.75rem;
    font-variant-numeric: tabular-nums;
  }
  .note,
  .bad {
    margin: 0;
    font-size: 0.82rem;
  }
  .note {
    color: var(--muted);
  }
  .bad {
    color: var(--red);
  }
  .pad {
    padding: 4px 12px;
  }
</style>
