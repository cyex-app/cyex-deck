<!-- V107-R36 Roles Manager: everyone with a role in your channel, like the dashboard's
     Community › Roles Manager. A chip per role with ⊖ to take it (asks once more, inline) and
     + to give one; last modified as "2 years ago", the date on hover; filter, sort, search;
     Add (a name, then roles). VIP slots up top: adding a VIP is off when they're all taken or
     locked. Rust runs every change and reads the lists again (`rolesIpc`). -->
<script lang="ts">
  import Avatar from '../../components/Avatar.svelte';
  import Button from '../../components/Button.svelte';
  import EmptyState from '../../components/EmptyState.svelte';
  import Icon from '../../components/Icon.svelte';
  import IconButton from '../../components/IconButton.svelte';
  import Loading from '../../components/Loading.svelte';
  import { openMenu, type MenuEntry } from '../../components/menu.svelte';
  import ConfirmCallout from '../../components/ConfirmCallout.svelte';
  import Card from '../../components/PanelCard.svelte';
  import SearchField from '../../components/SearchField.svelte';
  import Select from '../../components/Select.svelte';
  import SortControl from '../../components/SortControl.svelte';
  import { tooltip } from '../../components/tooltip.svelte';
  import type { ChannelRole } from '../../ipc/bindings/ChannelRole';
  import type { RoleMember } from '../../ipc/bindings/RoleMember';
  import type { RolesView } from '../../ipc/bindings/RolesView';
  import { rolesIpc } from '../../ipc/roles';
  import { errorText } from '../../lib/errors';
  import { toast } from '../../lib/toast.svelte';
  import { cleanLogin, offFor, ROLE_HINT, ROLE_NAME, ROLES, roleCounts, type RoleFilter, ROLE_SORT, shownMembers, SORTS } from './rolesManager';
  import { focusIn, onEscape } from './onEscape';
  import SmBar from './SmBar.svelte';
  import SmProblem from './SmProblem.svelte';
  import { useOwner } from './owner';
  import When from './When.svelte';
  import { whoParts } from '../../lib/who.svelte';

  // V109-C04 Shared with the creator dashboard: your channel there is the picked account's.
  const owner = useOwner();
  const m = $derived(owner.who);

  let view = $state<RolesView | null>(null);
  let loading = $state(true);
  let failed = $state('');
  let query = $state('');
  let filter = $state<RoleFilter>('all');
  let sort = $state.raw(ROLE_SORT);
  /** Rows with a change running, by login. */
  let busy = $state<Record<string, boolean>>({});
  /** The chip waiting for its second click: `login/role`. */
  /** V108-F15 (S3-02) The role chip waiting for its second click (the confirm bubble). */
  let armed = $state<{ anchor: HTMLElement; pressX?: number; role: ChannelRole; who: RoleMember } | null>(null);
  let now = $state(Date.now());

  let adding = $state(false);
  let newLogin = $state('');
  let picked = $state<ChannelRole[]>([]);

  const members = $derived(view?.members ?? []);
  const counts = $derived(roleCounts(members));
  const shown = $derived(shownMembers(members, filter, query, sort));
  const vips = $derived(view?.vips ?? null);
  const vipNote = $derived(vips?.why ?? null);

  async function load() {
    if (!m) return;
    loading = true;
    try {
      view = await rolesIpc.view(m.accountId, m.login);
      failed = '';
      now = Date.now();
    } catch (e) {
      failed = errorText(e);
      // V107-N4C The list stays up: say the refresh failed, or it looks like it worked.
      if (view) toast.error(failed);
    } finally {
      loading = false;
    }
  }
  $effect(() => {
    void m?.accountId;
    void load();
  });

  const holdsOf = (login: string) => members.find((x) => x.login === login)?.roles ?? [];

  /** V107-R42 One change (Rust picks the order and says the line); true when it all went
   *  through. */
  async function change(login: string, give: ChannelRole[], take: ChannelRole[]): Promise<boolean> {
    if (!m) return false;
    busy[login] = true;
    try {
      const v = await rolesIpc.set(m.accountId, m.login, login, give, take);
      // Done, but the lists didn't come back: keep these and read again.
      if (v.note) void load();
      else view = v;
      now = Date.now();
      if (v.line) toast.success(v.line);
      return true;
    } catch (e) {
      toast.error(errorText(e));
      // The lists may have moved anyway (a swap that half went through).
      void load();
      return false;
    } finally {
      busy[login] = false;
    }
  }

  function arm(e: MouseEvent, who: RoleMember, role: ChannelRole) {
    armed = { anchor: e.currentTarget as HTMLElement, pressX: e.detail === 0 ? undefined : e.clientX, role, who };
  }

  function addMenu(e: MouseEvent, r: RoleMember) {
    const items: MenuEntry[] = ROLES.filter((role) => !r.roles.includes(role)).map((role) => {
      const why = offFor(role, r.roles, vips);
      return {
        label: ROLE_NAME[role],
        note: why ?? ROLE_HINT[role],
        disabled: !!why,
        run: () => void change(r.login, [role], []),
      };
    });
    openMenu(e.currentTarget as HTMLElement, items, 'start');
  }

  const filters = $derived([
    { value: 'all', label: `All roles (${counts.all})` },
    ...ROLES.map((r) => ({ value: r, label: `${ROLE_NAME[r]} (${counts[r]})` })),
  ]);

  function flip(role: ChannelRole) {
    picked = picked.includes(role) ? picked.filter((r) => r !== role) : [...picked, role];
  }

  async function submitAdd() {
    const login = cleanLogin(newLogin);
    if (!login || !picked.length) return;
    const holds = holdsOf(login);
    const want = picked.filter((r) => !holds.includes(r));
    if (!want.length) {
      toast.info(`${login} has those roles already.`);
      return;
    }
    if (await change(login, want, [])) {
      newLogin = '';
      picked = [];
      adding = false;
    }
  }

  const newHolds = $derived(holdsOf(cleanLogin(newLogin)));
</script>

<Card title="Roles manager" flush>
  {#snippet tools()}
    <IconButton icon="refresh" label="Refresh" size={14} disabled={loading} onclick={() => void load()} />
    <IconButton icon="plus" label="Add" hint="Give someone a role." size={14} active={adding} toggle onclick={() => (adding = !adding)} />
  {/snippet}

  {#if adding}
    <form
      class="add"
      onsubmit={(e) => {
        e.preventDefault();
        void submitAdd();
      }}
      use:onEscape={() => (adding = false)}
    >
      <input class="field" placeholder="Username" aria-label="Username" bind:value={newLogin} spellcheck="false" autocomplete="off" use:focusIn />
      <div class="picks" role="group" aria-label="Roles to give">
        {#each ROLES as r (r)}
          {@const has = newHolds.includes(r)}
          {@const why = offFor(r, newHolds, vips)}
          <button
            type="button"
            class="pick"
            class:on={picked.includes(r) || has}
            class:off={has || !!why}
            aria-disabled={has || !!why}
            aria-pressed={picked.includes(r) || has}
            onclick={() => !has && !why && flip(r)}
            use:tooltip={{ label: ROLE_NAME[r], hint: has ? 'They have it.' : (why ?? ROLE_HINT[r]) }}>{ROLE_NAME[r]}</button
          >
        {/each}
      </div>
      <div class="row">
        <Button small variant="primary" type="submit" disabled={!cleanLogin(newLogin) || !picked.length || busy[cleanLogin(newLogin)]}>Add</Button>
        <Button small variant="ghost" onclick={() => (adding = false)}>Cancel</Button>
      </div>
    </form>
  {/if}

  {#if loading && !view}
    <Loading rows={5} label="Loading roles" />
  {:else if failed && !view}
    <SmProblem text={failed} onretry={() => void load()} />
  {:else if !members.length}
    <EmptyState icon="shield" text="Nobody has a role in your channel yet." />
  {:else}
    <SmBar>
      <div class="filters">
        <span class="grow"><SearchField small bind:value={query} placeholder="Search names" /></span>
        {#if vips}
          <span
            class="slots"
            class:warn={!!vipNote}
            use:tooltip={{ label: vipNote ?? (vips.allowed == null ? 'VIP slots' : `${vips.allowed - vips.used} VIP slots left`), hint: vipNote ? undefined : 'More unlock through Twitch achievements.' }}
            >{vips.label}</span
          >
        {/if}
      </div>
      <div class="filters">
        <span class="pickone"><Select label="Role" width="100%" value={filter} options={filters} onchange={(v) => (filter = v as RoleFilter)} /></span>
        <SortControl keys={SORTS} {sort} label="Sort people" width="100%" onchange={(s) => (sort = s)} />
      </div>
    </SmBar>
    <ul>
      {#each shown as r (r.id || r.login)}
        <li class:busy={busy[r.login]}>
          <Avatar src={r.avatar} name={r.display} size={28} />
          <div class="main">
            <div class="top">
              <span class="name">{whoParts(r.login, r.display).name}</span>
              {#if whoParts(r.login, r.display).extra}<span class="login">{whoParts(r.login, r.display).extra}</span>{/if}
              {#if r.modified}<span class="at"><When at={r.modified} {now} /></span>{/if}
            </div>
            <div class="chips">
              {#each r.roles as role, i (i)}
                <span class="chip">
                  {ROLE_NAME[role]}
                  <button class="rm" aria-label="Remove {ROLE_NAME[role]}" disabled={busy[r.login]} onclick={(e) => arm(e, r, role)}>
                    <svg viewBox="0 0 16 16" width="13" height="13" aria-hidden="true"
                      ><circle cx="8" cy="8" r="6.25" fill="none" stroke="currentColor" stroke-width="1.5" /><path d="M5 8h6" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" /></svg
                    >
                  </button>
                </span>
              {/each}
              {#if r.roles.length < ROLES.length}
                <button class="chip plus" aria-label="Add a role for {r.display}" disabled={busy[r.login]} onclick={(e) => addMenu(e, r)}>
                  <Icon name="plus" size={12} />
                </button>
              {/if}
            </div>
          </div>
        </li>
      {/each}
    </ul>
    {#if !shown.length}<p class="note pad">Nobody matches.</p>{/if}
    {#if view?.truncated}<p class="note pad">Some may be missing. Refresh to try again.</p>{/if}
  {/if}
</Card>
{#if armed}
  {@const a = armed}
  <ConfirmCallout
    anchor={a.anchor}
    pressX={a.pressX}
    label="Click to remove {ROLE_NAME[a.role]}"
    onconfirm={() => {
      // {@const} follows armed, so read it before clearing.
      const { who, role } = a;
      armed = null;
      void change(who.login, [], [role]);
    }}
    ondismiss={() => {
      const { anchor } = a;
      armed = null;
      anchor.focus({ preventScroll: true });
    }}
  />
{/if}

<style>
  .grow {
    flex: 1 1 140px;
    min-width: 0;
  }
  .slots {
    padding: 1px 6px;
    border: 1px solid var(--border);
    border-radius: var(--r-surface);
    color: var(--muted);
    font-size: 0.72rem;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .slots.warn {
    color: var(--yellow);
    border-color: color-mix(in srgb, var(--yellow) 45%, transparent);
  }
  .add {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px;
    border-bottom: 1px solid var(--border);
  }
  .picks {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .pick {
    padding: 2px 8px;
    border: 1px solid var(--border-strong);
    border-radius: var(--r-inner-3);
    background: transparent;
    color: var(--muted);
    font-size: 0.75rem;
    cursor: pointer;
  }
  .pick:hover:not(.off) {
    background: var(--surface-hover);
    color: var(--text);
  }
  .pick.on {
    border-color: var(--accent-border);
    background: var(--accent-dim);
    color: var(--text);
  }
  .pick.off {
    cursor: default;
    opacity: 0.55;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  ul {
    margin: 0;
    padding: 4px;
    list-style: none;
  }
  li {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 6px;
    border-radius: var(--r-inner-3);
    transition: opacity var(--fast) var(--ease);
  }
  li:hover {
    background: var(--row-hover);
  }
  li.busy {
    opacity: 0.6;
  }
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .top {
    display: flex;
    align-items: baseline;
    gap: 6px;
    min-width: 0;
  }
  .name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
    font-size: 0.85rem;
  }
  .login {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--dim);
    font-size: 0.75rem;
  }
  .pickone {
    flex: 1 1 120px;
    min-width: 0;
  }
  .at {
    margin-left: auto;
    flex-shrink: 0;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    height: 20px;
    padding: 0 3px 0 7px;
    border: 1px solid var(--border-strong);
    border-radius: var(--r-compact);
    background: var(--elevated);
    color: var(--text);
    font-size: 0.72rem;
    white-space: nowrap;
  }
  .rm {
    position: relative;
    display: inline-flex;
    padding: 1px;
    border: 0;
    border-radius: var(--r-pill);
    background: transparent;
    color: var(--dim);
    cursor: pointer;
  }
  /* V110-A18 25 px to hit, 15 px to see. */
  .rm::before {
    content: '';
    position: absolute;
    inset: -5px;
  }
  .rm:hover:not(:disabled) {
    color: var(--red);
  }
  .chip.plus {
    position: relative;
    padding: 0 5px;
    background: transparent;
    border-style: dashed;
    color: var(--muted);
    cursor: pointer;
  }
  /* V110-A18 24 px tall to hit. */
  .chip.plus::before {
    content: '';
    position: absolute;
    inset: -2px 0;
  }
  .chip.plus:hover:not(:disabled) {
    color: var(--text);
    border-color: var(--muted);
  }
  button:disabled {
    cursor: default;
  }
  .pad {
    padding: 4px 12px;
  }
</style>
