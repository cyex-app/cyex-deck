<!-- V116-T1..T8 Dashboard › Community › Teams: Invitations (only when any), Your teams, Teams you own
     (only when any) and Make a team. Built from the source's capability set (`view.can`): an
     action the source can't do is not shown. Against Twitch today that is none (Helix reads only),
     so a real account sees its teams, their members and a note on how teams start; the mocks
     build can do everything (tools/mock/teams.mjs). Writes reload the view; nothing is optimistic. -->
<script lang="ts">
  import Button from '../../components/Button.svelte';
  import ConfirmCallout from '../../components/ConfirmCallout.svelte';
  import EmptyState from '../../components/EmptyState.svelte';
  import IconButton from '../../components/IconButton.svelte';
  import Loading from '../../components/Loading.svelte';
  import Card from '../../components/PanelCard.svelte';
  import Toggle from '../../components/Toggle.svelte';
  import type { DashMyTeam } from '../../ipc/bindings/DashMyTeam';
  import type { DashTeamRoster } from '../../ipc/bindings/DashTeamRoster';
  import type { DashTeams } from '../../ipc/bindings/DashTeams';
  import type { DashTeamWrite } from '../../ipc/bindings/DashTeamWrite';
  import { dashIpc } from '../../ipc/dashboard';
  import { errorText } from '../../lib/errors';
  import { formatDate, formatNumber } from '../../lib/format';
  import { toast } from '../../lib/toast.svelte';
  import { whoParts } from '../../lib/who.svelte';
  import { discover } from '../discover/discover.svelte';
  import { useOwner } from '../streammanager/owner';
  import SmProblem from '../streammanager/SmProblem.svelte';
  import OwnedTeam from './OwnedTeam.svelte';
  import TeamForm from './TeamForm.svelte';
  import TeamLogo from './TeamLogo.svelte';
  import { byId, canLeave, canMakePrimary, inviteWhen, membersText, shown } from './teams';

  const owner = useOwner();
  const account = $derived(owner.account ?? owner.who?.accountId ?? null);

  let view = $state<DashTeams | null>(null);
  let loading = $state(true);
  let failed = $state('');

  let seq = 0;
  async function load() {
    const mine = ++seq;
    loading = true;
    try {
      const v = await dashIpc.teams(owner.account);
      if (mine !== seq) return;
      view = v;
      failed = '';
    } catch (e) {
      if (mine !== seq) return;
      failed = errorText(e);
      if (view) toast.error(failed);
    } finally {
      if (mine === seq) loading = false;
    }
  }
  void load();

  const show = $derived(shown(view ?? { can: [], invites: [], teams: [] }));
  const owned = $derived((view?.teams ?? []).filter((t) => t.owned));

  /** Keys with a write on the way; the rest stays usable. */
  let busy = $state<ReadonlySet<string>>(new Set());
  const isBusy = (key: string) => busy.has(key);

  async function act(change: DashTeamWrite, done: string, key: string): Promise<boolean> {
    if (busy.has(key)) return false;
    busy = new Set([...busy, key]);
    try {
      await dashIpc.teamAct(change, owner.account);
      toast.success(done);
      await load();
      return true;
    } catch (e) {
      toast.error(errorText(e));
      return false;
    } finally {
      busy = new Set([...busy].filter((x) => x !== key));
    }
  }

  // V108-C21 The second click, on a bubble beside the pressed button.
  let armed = $state<{ anchor: HTMLElement; pressX?: number; label: string; run: () => void } | null>(null);
  function ask(e: MouseEvent, label: string, run: () => void) {
    armed = { anchor: e.currentTarget as HTMLElement, pressX: e.clientX || undefined, label, run };
  }

  // Members of a team you're on, shown on demand.
  let open = $state<string | null>(null);
  let roster = $state<Record<string, DashTeamRoster | string>>({});
  async function members(t: DashMyTeam) {
    const id = t.team.id;
    open = open === id ? null : id;
    if (open !== id || (roster[id] && typeof roster[id] !== 'string')) return;
    try {
      roster = { ...roster, [id]: await dashIpc.teamRoster(id, owner.account) };
    } catch (e) {
      roster = { ...roster, [id]: errorText(e) };
    }
  }

  let making = $state(false);
</script>

<Card title="Teams" flush>
  {#snippet tools()}
    <IconButton icon="refresh" label="Refresh" size={14} disabled={loading} onclick={() => void load()} />
  {/snippet}
  {#if loading && !view}
    <div class="skel" aria-hidden="true"><span class="h"></span></div>
    <Loading rows={3} label="Loading teams" />
  {:else if failed && !view}
    <SmProblem text={failed} onretry={() => void load()} />
  {:else if view}
    {#if show.invites}
      <section aria-labelledby="t-inv">
        <h4 id="t-inv">Invitations <span class="count">{formatNumber(view.invites.length)}</span></h4>
        <ul class="rows">
          {#each byId(view.invites, (x) => x.id) as i (i.id)}
            {@const when = inviteWhen(i)}
            {@const from = i.from ? whoParts(i.from.login, i.from.displayName) : null}
            <li>
              <TeamLogo src={i.team.logo} name={i.team.displayName} />
              <div class="main">
                <span class="name"><bdi>{i.team.displayName}</bdi></span>
                <span class="sub">
                  {#if from}<span>From <bdi>{from.name}</bdi>{#if from.extra}{' '}<span class="extra">{from.extra}</span>{/if}</span>{/if}
                  {#if i.team.members !== null}<span>{membersText(i.team.members)}</span>{/if}
                  {#if i.sentAt}<span>Sent {formatDate(new Date(i.sentAt))}</span>{/if}
                  {#if when.ends}<span class:ended={when.expired}>{when.ends}</span>{/if}
                </span>
              </div>
              <span class="acts">
                {#if show.accept && !when.expired}
                  <Button small variant="primary" disabled={isBusy(`i/${i.id}`)} onclick={() => void act({ kind: 'accept', invite: i.id }, `You joined ${i.team.displayName}.`, `i/${i.id}`)}>Accept</Button>
                {/if}
                {#if show.decline}
                  <Button
                    small
                    disabled={isBusy(`i/${i.id}`)}
                    onclick={(e) => ask(e, 'Click to decline', () => void act({ kind: 'decline', invite: i.id }, 'Invite declined.', `i/${i.id}`))}
                  >{when.expired ? 'Dismiss' : 'Decline'}</Button>
                {/if}
              </span>
            </li>
          {/each}
        </ul>
      </section>
    {/if}

    <section aria-labelledby="t-mine">
      <h4 id="t-mine">Your teams{#if view.teams.length}{' '}<span class="count">{formatNumber(view.teams.length)}</span>{/if}</h4>
      {#if !view.teams.length}
        <EmptyState icon="users" text="You’re not on a team yet." />
      {:else}
        <ul class="rows">
          {#each byId(view.teams, (x) => x.team.id) as t (t.team.id)}
            {@const r = roster[t.team.id]}
            <li class="team">
              <div class="line">
                <TeamLogo src={t.team.logo} name={t.team.displayName} />
                <div class="main">
                  <span class="name">
                    <bdi>{t.team.displayName}</bdi>
                    {#if t.primary}<span class="chip">Primary</span>{/if}
                    {#if t.owned}<span class="chip">Owner</span>{/if}
                  </span>
                  <span class="sub">
                    {#if t.team.members !== null}<span>{membersText(t.team.members)}</span>{/if}
                    {#if t.owner && !t.owned}{@const o = whoParts(t.owner.login, t.owner.displayName)}<span>Run by <bdi>{o.name}</bdi></span>{/if}
                    {#if t.team.createdAt}<span>Since {formatDate(new Date(t.team.createdAt))}</span>{/if}
                  </span>
                </div>
                <span class="acts">
                  <Button small variant="ghost" onclick={() => void members(t)}>{open === t.team.id ? 'Hide members' : 'Members'}</Button>
                  <Button small variant="ghost" onclick={() => discover.openTeam(t.team.name, t.team.displayName)}>Open team page</Button>
                </span>
              </div>
              {#if (show.stats && !t.owned && t.sharesStats !== null) || canMakePrimary(show, t) || canLeave(show, t)}
                <div class="line more">
                  {#if show.stats && !t.owned && t.sharesStats !== null}
                    <span class="stat"><Toggle label="Share my stats with the owner" checked={t.sharesStats} disabled={isBusy(`t/${t.team.id}`)} onchange={(on) => void act({ kind: 'stats', team: t.team.id, on }, on ? 'Your stats are shared.' : 'Your stats are no longer shared.', `t/${t.team.id}`)} />Share my stats with the owner</span>
                  {/if}
                  <span class="grow"></span>
                  {#if canMakePrimary(show, t)}
                    <Button small disabled={isBusy(`t/${t.team.id}`)} onclick={() => void act({ kind: 'primary', team: t.team.id }, `${t.team.displayName} shows on your channel now.`, `t/${t.team.id}`)}>Make primary</Button>
                  {/if}
                  {#if canLeave(show, t)}
                    <Button
                      small
                      variant="ghost"
                      disabled={isBusy(`t/${t.team.id}`)}
                      onclick={(e) => ask(e, 'Click to leave the team', () => void act({ kind: 'leave', team: t.team.id }, `You left ${t.team.displayName}.`, `t/${t.team.id}`))}
                    >Leave</Button>
                  {/if}
                </div>
              {/if}
              {#if open === t.team.id}
                <div class="members">
                  {#if !r}
                    <Loading rows={2} label="Loading members" />
                  {:else if typeof r === 'string'}
                    <p class="note bad">{r}</p>
                  {:else if !r.members.length}
                    <p class="note">Nobody on the team yet.</p>
                  {:else}
                    <ul class="names">
                      {#each byId(r.members, (x) => x.id) as m (m.id)}
                        {@const w = whoParts(m.login, m.displayName)}
                        <li><bdi>{w.name}</bdi>{#if w.extra}{' '}<span class="extra">{w.extra}</span>{/if}</li>
                      {/each}
                    </ul>
                  {/if}
                </div>
              {/if}
            </li>
          {/each}
        </ul>
      {/if}
    </section>

    {#if show.owned}
      <section aria-labelledby="t-own">
        <h4 id="t-own">Teams you own</h4>
        {#each byId(owned, (x) => x.team.id) as t (t.team.id)}
          <OwnedTeam mine={t} {show} {account} {act} {isBusy} {ask} />
        {/each}
      </section>
    {/if}

    <section aria-labelledby="t-new">
      <h4 id="t-new">Make a team</h4>
      {#if show.create}
        {#if making}
          <TeamForm
            fresh
            busy={isBusy('create')}
            oncancel={() => (making = false)}
            onsave={async (f) => {
              if (await act({ kind: 'create', team: { name: f.name, displayName: f.displayName, about: f.about } }, `${f.displayName} is ready.`, 'create')) making = false;
            }}
          />
        {:else}
          <div><Button small icon="plus" onclick={() => (making = true)}>New team</Button></div>
        {/if}
      {:else}
        <p class="note">Twitch sets teams up for Partners. Ask Twitch support to start one.</p>
      {/if}
    </section>
  {/if}
</Card>
{#if armed}
  {@const a = armed}
  <ConfirmCallout
    anchor={a.anchor}
    pressX={a.pressX}
    label={a.label}
    onconfirm={() => {
      const { run } = a;
      armed = null;
      run();
    }}
    ondismiss={() => {
      const { anchor } = a;
      armed = null;
      anchor.focus({ preventScroll: true });
    }}
  />
{/if}

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 12px;
  }
  section + section {
    border-top: 1px solid var(--border);
  }
  h4 {
    margin: 0;
    font-size: 0.8rem;
    font-weight: 700;
  }
  .count {
    color: var(--dim);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  .skel {
    padding: 12px 12px 0;
  }
  .skel .h {
    display: block;
    width: 90px;
    height: 10px;
    border-radius: var(--r-inner-3);
    background: var(--surface-hover);
  }
  .rows {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .rows > li {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px;
    border-radius: var(--r-surface);
  }
  .rows > li:hover {
    background: var(--row-hover);
  }
  .rows > li.team {
    flex-direction: column;
    align-items: stretch;
    gap: 6px;
  }
  .line {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }
  .line.more {
    flex-wrap: wrap;
    gap: 6px;
    padding-left: 42px;
  }
  .grow {
    flex: 1;
  }
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .name {
    font-size: 0.85rem;
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  .sub {
    color: var(--dim);
    font-size: 0.75rem;
    overflow-wrap: anywhere;
  }
  /* The dot hangs on the fact before it, so a wrap never starts a line with it. */
  .sub > span:not(:last-child)::after {
    content: '\00a0· ';
  }
  .ended {
    color: var(--red);
  }
  .chip {
    display: inline-block;
    margin-left: 6px;
    padding: 0 6px;
    border-radius: var(--r-control);
    background: var(--surface-hover);
    color: var(--muted);
    font-size: 0.7rem;
    font-weight: 600;
    vertical-align: 1px;
  }
  .acts {
    flex: none;
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 4px;
  }
  .stat {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-size: 0.8rem;
    color: var(--muted);
  }
  .members {
    padding-left: 42px;
  }
  .names {
    margin: 0;
    padding: 0;
    list-style: none;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
    gap: 2px 12px;
    max-height: 240px;
    overflow-y: auto;
    font-size: 0.8rem;
  }
  .names li {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .extra {
    color: var(--dim);
  }
  .note {
    margin: 0;
    color: var(--muted);
    font-size: 0.8rem;
  }
  .bad {
    color: var(--red);
  }
  /* Narrow: actions under the name. */
  @container (max-width: 520px) {
    .rows > li:not(.team),
    .line:not(.more) {
      flex-wrap: wrap;
    }
    .acts {
      justify-content: flex-start;
      padding-left: 42px;
      width: 100%;
    }
    .line.more,
    .members {
      padding-left: 0;
    }
  }
</style>
