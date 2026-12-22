<!-- V116-T6 One team you own: its info (Edit), members (Remove), Invite a channel and the invites
     still open (Cancel). Every control waits on the source's capability set (`show`). -->
<script lang="ts">
  import Button from '../../components/Button.svelte';
  import IconButton from '../../components/IconButton.svelte';
  import Loading from '../../components/Loading.svelte';
  import SearchField from '../../components/SearchField.svelte';
  import type { ChannelInfo } from '../../ipc/bindings/ChannelInfo';
  import type { DashMyTeam } from '../../ipc/bindings/DashMyTeam';
  import type { DashTeamRoster } from '../../ipc/bindings/DashTeamRoster';
  import type { DashTeamWrite } from '../../ipc/bindings/DashTeamWrite';
  import { dashIpc } from '../../ipc/dashboard';
  import { errorText } from '../../lib/errors';
  import { formatDate, formatNumber } from '../../lib/format';
  import { whoParts, whoText } from '../../lib/who.svelte';
  import ChannelPicker from '../tabs/ChannelPicker.svelte';
  import TeamForm from './TeamForm.svelte';
  import TeamLogo from './TeamLogo.svelte';
  import { byId } from './teams';
  import type { Shown } from './teams';

  interface Props {
    mine: DashMyTeam;
    show: Shown;
    account: string | null;
    /** Runs a write under `key` (busy, toast, reload); true when it went through. */
    act: (change: DashTeamWrite, done: string, key: string) => Promise<boolean>;
    isBusy: (key: string) => boolean;
    /** The second-click bubble on the pressed button. */
    ask: (e: MouseEvent, label: string, run: () => void) => void;
  }

  let { mine, show, account, act, isBusy, ask }: Props = $props();
  const t = $derived(mine.team);

  let roster = $state<DashTeamRoster | null>(null);
  let failed = $state('');
  let seq = 0;
  async function load() {
    const n = ++seq;
    failed = '';
    try {
      const r = await dashIpc.teamRoster(t.id, account);
      if (n === seq) roster = r;
    } catch (e) {
      if (n === seq) failed = errorText(e);
    }
  }
  void load();

  let editing = $state(false);
  let query = $state('');
  let text = $state('');
  let picked = $state<ChannelInfo | null>(null);

  const members = $derived(roster?.members ?? []);
  const shownMembers = $derived.by(() => {
    const q = query.trim().toLowerCase();
    if (!q) return members;
    return members.filter((m) => m.login.toLowerCase().includes(q) || m.displayName.toLowerCase().includes(q));
  });

  async function run(change: DashTeamWrite, done: string, key: string) {
    if (await act(change, done, key)) await load();
  }

  async function invite() {
    const who = picked;
    if (!who) return;
    await run({ kind: 'invite', team: t.id, login: who.login }, `Invited ${whoText(who.login, who.name)}.`, `${t.id}/invite`);
    text = '';
    picked = null;
  }
</script>

<div class="owned">
  <div class="info">
    <TeamLogo src={t.logo} name={t.displayName} size={40} />
    <div class="main">
      <span class="name"><bdi>{t.displayName}</bdi></span>
      <span class="sub">Link name {t.name}{t.createdAt ? ` · Since ${formatDate(new Date(t.createdAt))}` : ''}</span>
    </div>
    {#if show.edit && !editing}
      <Button small icon="pencil" onclick={() => (editing = true)}>Edit</Button>
    {/if}
  </div>
  {#if editing}
    <TeamForm
      displayName={t.displayName}
      about={t.about}
      busy={isBusy(`${t.id}/edit`)}
      oncancel={() => (editing = false)}
      onsave={async (f) => {
        if (await act({ kind: 'edit', team: t.id, edit: { displayName: f.displayName, about: f.about } }, 'Team saved.', `${t.id}/edit`)) editing = false;
      }}
    />
  {:else if t.about}
    <p class="about" dir="auto">{t.about}</p>
  {/if}

  {#if show.invite}
    <div class="block">
      <h5>Invite a channel</h5>
      <div class="add">
        <div class="picker" role="presentation" onkeydown={(e) => { if (e.key === 'Escape' && text) { e.stopPropagation(); text = ''; } }}>
          <ChannelPicker bind:text bind:picked onsubmit={() => void invite()} />
        </div>
        <Button disabled={!picked || isBusy(`${t.id}/invite`)} onclick={() => void invite()}>Invite</Button>
      </div>
    </div>
  {/if}

  {#if !roster && !failed}
    <Loading rows={3} label="Loading members" />
  {:else if failed && !roster}
    <p class="note bad">{failed} <Button variant="link" onclick={() => void load()}>Retry</Button></p>
  {:else if roster}
    {#if roster.pending.length}
      <div class="block">
        <h5>Waiting for an answer <span class="count">{formatNumber(roster.pending.length)}</span></h5>
        <ul class="people">
          {#each byId(roster.pending, (x) => x.id) as p (p.id)}
            {@const w = whoParts(p.who.login, p.who.displayName)}
            <li>
              <span class="who"><bdi>{w.name}</bdi>{#if w.extra}{' '}<span class="extra">{w.extra}</span>{/if}</span>
              {#if p.sentAt}<span class="when">Sent {formatDate(new Date(p.sentAt))}</span>{/if}
              {#if show.cancel}
                <Button
                  small
                  variant="ghost"
                  disabled={isBusy(`${t.id}/p/${p.id}`)}
                  onclick={(e) => ask(e, 'Click to cancel the invite', () => void run({ kind: 'cancel', team: t.id, invite: p.id }, 'Invite cancelled.', `${t.id}/p/${p.id}`))}
                >Cancel invite</Button>
              {/if}
            </li>
          {/each}
        </ul>
      </div>
    {/if}
    <div class="block">
      <div class="bar">
        <h5>Members <span class="count">{formatNumber(members.length)}</span></h5>
        {#if members.length > 8}<span class="search"><SearchField small bind:value={query} placeholder="Search members" /></span>{/if}
        <IconButton icon="refresh" label="Refresh members" size={13} onclick={() => void load()} />
      </div>
      <ul class="people scroll">
        {#each byId(shownMembers, (x) => x.id) as m (m.id)}
          {@const w = whoParts(m.login, m.displayName)}
          {@const you = m.id === account}
          <li>
            <span class="who"><bdi>{w.name}</bdi>{#if w.extra}{' '}<span class="extra">{w.extra}</span>{/if}</span>
            {#if you}<span class="chip">You</span>{/if}
            {#if show.remove && !you}
              <Button
                small
                variant="ghost"
                disabled={isBusy(`${t.id}/m/${m.id}`)}
                onclick={(e) => ask(e, `Click to remove ${whoText(m.login, m.displayName)}`, () => void run({ kind: 'remove', team: t.id, user: m.id }, `Removed ${whoText(m.login, m.displayName)}.`, `${t.id}/m/${m.id}`))}
              >Remove</Button>
            {/if}
          </li>
        {/each}
      </ul>
      {#if !shownMembers.length}<p class="note">{members.length ? 'Nobody matches.' : 'Nobody on the team yet.'}</p>{/if}
    </div>
  {/if}
</div>

<style>
  .owned {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 10px;
    border: 1px solid var(--border);
    border-radius: var(--r-surface);
  }
  .info {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .name {
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  .sub,
  .when {
    color: var(--dim);
    font-size: 0.75rem;
    overflow-wrap: anywhere;
  }
  .about {
    margin: 0;
    color: var(--muted);
    font-size: 0.8rem;
    white-space: pre-line;
    overflow-wrap: anywhere;
    max-height: 7.5em;
    overflow-y: auto;
  }
  .block {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  h5 {
    margin: 0;
    font-size: 0.78rem;
    font-weight: 700;
    color: var(--muted);
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .bar h5 {
    flex: 1;
  }
  .search {
    flex: 0 1 200px;
    min-width: 0;
  }
  .count {
    color: var(--dim);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  .add {
    display: flex;
    gap: 6px;
    align-items: flex-start;
  }
  .picker {
    flex: 1;
    min-width: 0;
  }
  .people {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
  }
  .scroll {
    max-height: 280px;
    overflow-y: auto;
  }
  .people li {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 30px;
    padding: 0 6px;
    border-radius: var(--r-inner-3);
  }
  .people li:hover {
    background: var(--row-hover);
  }
  .who {
    flex: 1;
    min-width: 0;
    font-size: 0.85rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .extra {
    color: var(--dim);
  }
  .chip {
    flex: none;
    padding: 1px 6px;
    border-radius: var(--r-control);
    background: var(--surface-hover);
    color: var(--muted);
    font-size: 0.7rem;
    font-weight: 600;
  }
  .note {
    margin: 0;
    color: var(--muted);
    font-size: 0.78rem;
  }
  .bad {
    color: var(--red);
  }
</style>
