<!-- V114-11 The channel's bans and timeouts (Helix Get Banned Users), newest first, a page of
     100 at a time with "Load more". Search covers what's loaded; a name not among them can be
     looked up. Unban (or lift a timeout) asks nothing more, like the usercard's. Follows live
     mod actions: an unban takes the row off, a new ban or timeout reads the list again. -->
<script lang="ts">
  import { untrack } from 'svelte';

  import Button from '../../components/Button.svelte';
  import IconButton from '../../components/IconButton.svelte';
  import NeedsSignIn from '../../components/NeedsSignIn.svelte';
  import Card from '../../components/PanelCard.svelte';
  import SearchField from '../../components/SearchField.svelte';
  import UserLink from '../../components/UserLink.svelte';
  import type { BannedUser } from '../../ipc/bindings/BannedUser';
  import type { ModLine } from '../../ipc/bindings/ModLine';
  import { modIpc } from '../../ipc/moderation';
  import { accounts } from '../../lib/accounts.svelte';
  import { errorText } from '../../lib/errors';
  import { ago, formatDate, formatTime } from '../../lib/format';
  import { latest } from '../../lib/latest';
  import { toast } from '../../lib/toast.svelte';
  import { banChanges, lookupOf, mergeBans, shownBans } from './banned';
  import { whoName } from '../../lib/who.svelte';

  let { account, login, actions }: { account: string; login: string; actions: ModLine[] } = $props();

  const SCOPES = ['moderation:read', 'moderator:manage:banned_users'];
  /** A new ban waits this long for more before the list is read again (a raid's wave). */
  const RELOAD_MS = 5000;

  const me = $derived(accounts.list.find((a) => a.userId === account));
  const can = $derived(Boolean(me?.helix) && SCOPES.some((s) => !me?.missingScopes.includes(s)));

  let list = $state<BannedUser[]>([]);
  let next = $state<string | null>(null);
  let loading = $state(false);
  let problem = $state('');
  let query = $state('');
  let busy = $state<Record<string, boolean>>({});
  let looking = $state(false);

  const rows = $derived(shownBans(list, query));
  const lookup = $derived(rows.length ? null : lookupOf(list, query));

  const guard = latest();
  function load() {
    if (!can) return;
    const ok = guard.begin();
    loading = true;
    modIpc
      .banned(account, login)
      .then((p) => {
        if (!ok()) return;
        list = p.users;
        next = p.next ?? null;
        problem = '';
      })
      .catch((e) => ok() && (problem = errorText(e)))
      .finally(() => ok() && (loading = false));
  }

  function more() {
    if (!next || loading) return;
    const ok = guard.begin();
    loading = true;
    modIpc
      .banned(account, login, next)
      .then((p) => {
        if (!ok()) return;
        list = mergeBans(list, p.users);
        next = p.next ?? null;
      })
      .catch((e) => ok() && toast.error(errorText(e)))
      .finally(() => ok() && (loading = false));
  }

  $effect(() => {
    if (can) load();
  });

  // Live: newer actions than the last seen; the first look only sets the mark.
  let seen = -1;
  let timer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const newest = actions.reduce((m, a) => (a.past ? m : Math.max(m, a.ts)), 0);
    if (seen < 0) {
      seen = newest;
      return;
    }
    if (newest <= seen) return;
    const { lifted, reload } = banChanges(actions, seen);
    seen = newest;
    untrack(() => {
      if (lifted.length) list = list.filter((b) => !lifted.includes(b.userLogin));
      if (reload) {
        clearTimeout(timer);
        timer = setTimeout(load, RELOAD_MS);
      }
    });
  });
  $effect(() => () => clearTimeout(timer));

  async function find(who: string) {
    looking = true;
    try {
      const b = await modIpc.bannedFind(account, login, who);
      if (b) list = mergeBans([b], list);
      else toast.info(`${who} isn’t banned here.`);
    } catch (e) {
      toast.error(errorText(e));
    } finally {
      looking = false;
    }
  }

  async function unban(b: BannedUser) {
    if (busy[b.userId]) return;
    busy[b.userId] = true;
    try {
      await modIpc.run(account, login, 'unban', b.userLogin);
      list = list.filter((x) => x.userId !== b.userId);
    } catch (e) {
      toast.error(errorText(e));
    } finally {
      busy[b.userId] = false;
    }
  }

  function until(iso: string): string {
    const d = new Date(iso);
    const today = d.toDateString() === new Date().toDateString();
    return `Timed out until ${today ? '' : `${formatDate(d)} `}${formatTime(d)}`;
  }
  const by = (b: BannedUser) => b.moderatorName || b.moderatorLogin;
</script>

<Card title="Banned users" flush>
  {#snippet tools()}
    {#if can}<IconButton icon="refresh" label="Refresh" size={14} disabled={loading} onclick={load} />{/if}
  {/snippet}
  {#if !can}
    <p class="gate"><NeedsSignIn kind="helix" {account} text="The ban list needs it." /></p>
  {:else}
    <div class="find">
      <SearchField bind:value={query} placeholder="Search" small />
    </div>
    {#if problem}
      <p class="empty">{problem} <Button small variant="link" onclick={load}>Retry</Button></p>
    {:else if !list.length && !query}
      <p class="empty">{loading ? 'Loading…' : 'Nobody is banned.'}</p>
    {:else if !rows.length}
      <p class="empty">
        Nothing matches.
        {#if lookup}<Button small variant="link" disabled={looking} onclick={() => void find(lookup)}>Look up {lookup}</Button>{/if}
      </p>
    {:else}
      <ul>
        {#each rows as b (b.userId)}
          <li>
            <div class="who">
              <span class="name"><UserLink channel={login} login={b.userLogin}>{whoName(b.userLogin, b.userName)}</UserLink></span>
              <span class="meta">
                {b.expiresAt ? until(b.expiresAt) : 'Banned'}{b.createdAt ? ` · ${ago(Date.parse(b.createdAt))}` : ''}{by(b) ? ` · by ${by(b)}` : ''}
              </span>
              {#if b.reason}<span class="reason">{b.reason}</span>{/if}
            </div>
            <Button small variant="ghost" disabled={busy[b.userId]} onclick={() => void unban(b)}>{b.expiresAt ? 'Lift' : 'Unban'}</Button>
          </li>
        {/each}
      </ul>
      {#if next && !query}
        <div class="more"><Button small variant="link" disabled={loading} onclick={more}>Load more</Button></div>
      {/if}
    {/if}
  {/if}
</Card>

<style>
  .gate {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    padding: 10px;
    color: var(--muted);
    font-size: 0.78rem;
  }
  .find {
    display: flex;
    flex: none;
    padding: 8px 10px;
    border-bottom: 1px solid var(--border);
  }
  .find > :global(:first-child) {
    flex: 1;
    min-width: 0;
  }
  ul {
    margin: 0;
    padding: 4px 0;
    list-style: none;
  }
  li {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 36px;
    padding: 4px 6px 4px 10px;
  }
  li:hover {
    background: var(--surface-hover);
  }
  .who {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  .name,
  .meta,
  .reason {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .name {
    font-size: 0.82rem;
    font-weight: 600;
  }
  .meta,
  .reason {
    color: var(--muted);
    font-size: 0.72rem;
    font-variant-numeric: tabular-nums;
  }
  .more {
    padding: 4px 10px 10px;
  }
  .empty {
    margin: 0;
    padding: 10px;
    color: var(--muted);
    font-size: 0.8rem;
  }
</style>
