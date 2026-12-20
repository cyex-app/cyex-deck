<!-- V114-22 Dashboard › Viewer rewards › Power-ups: the Bits rewards your channel made.
     Listed with the Bits sign-in every account has; making, changing and deleting need the
     Power-ups permission (Add under the list). Twitch's Custom Power-up API is in open beta,
     and only the app that made a Power-up can change it. -->
<script lang="ts">
  import Button from '../../components/Button.svelte';
  import EmptyState from '../../components/EmptyState.svelte';
  import Icon from '../../components/Icon.svelte';
  import IconButton from '../../components/IconButton.svelte';
  import Loading from '../../components/Loading.svelte';
  import { openMenuAt } from '../../components/menu.svelte';
  import NeedsSignIn from '../../components/NeedsSignIn.svelte';
  import Card from '../../components/PanelCard.svelte';
  import Toggle from '../../components/Toggle.svelte';
  import type { DashPowerUp } from '../../ipc/bindings/DashPowerUp';
  import type { DashPowerUpEdit } from '../../ipc/bindings/DashPowerUpEdit';
  import type { DashPowerUpSwitch } from '../../ipc/bindings/DashPowerUpSwitch';
  import { dashIpc } from '../../ipc/dashboard';
  import { accounts } from '../../lib/accounts.svelte';
  import { errorText } from '../../lib/errors';
  import { formatNumber } from '../../lib/format';
  import { toast } from '../../lib/toast.svelte';
  import { focusBack } from '../streammanager/onEscape';
  import { useOwner } from '../streammanager/owner';
  import SmProblem from '../streammanager/SmProblem.svelte';
  import { blank, facts, MANAGE_SCOPE, MAX_POWER_UPS, toEdit } from './powerUps';
  import PowerUpForm from './PowerUpForm.svelte';
  import { hasScope } from './scope';

  const owner = useOwner();
  const id = $derived(owner.account ?? owner.who?.accountId ?? null);
  const can = $derived(hasScope(accounts.list.find((a) => a.userId === id), MANAGE_SCOPE));

  let list = $state<DashPowerUp[] | null>(null);
  let loading = $state(true);
  let failed = $state('');
  /** `new`, a Power-up id being edited, or null. */
  let editing = $state<string | null>(null);
  /** Rows (or `new`) with a write on the way; the others stay usable. */
  let busy = $state<ReadonlySet<string>>(new Set());
  const isBusy = (key: string) => busy.has(key);

  const rows = $derived(list ?? []);
  const full = $derived(rows.length >= MAX_POWER_UPS);

  let seq = 0;
  async function load() {
    const mine = ++seq;
    loading = true;
    try {
      const r = await dashIpc.powerUps(owner.account);
      if (mine !== seq) return;
      list = r;
      failed = '';
    } catch (e) {
      if (mine !== seq) return;
      failed = errorText(e);
      if (list) toast.error(failed);
    } finally {
      if (mine === seq) loading = false;
    }
  }
  void load();

  async function hold(key: string, run: () => Promise<void>) {
    if (busy.has(key)) return;
    busy = new Set([...busy, key]);
    try {
      await run();
    } catch (e) {
      toast.error(errorText(e));
    } finally {
      busy = new Set([...busy].filter((x) => x !== key));
    }
  }

  /** What Twitch kept goes into the list; without an answer the list is read again. */
  function put(p: DashPowerUp | null) {
    if (!p) return void load();
    const have = rows.some((x) => x.id === p.id);
    list = have ? rows.map((x) => (x.id === p.id ? p : x)) : [...rows, p];
  }

  function save(edit: DashPowerUpEdit) {
    const key = editing ?? 'new';
    void hold(key, async () => {
      if (key === 'new') {
        put(await dashIpc.createPowerUp(edit, owner.account));
        toast.success('Power-up created.');
      } else {
        put(await dashIpc.updatePowerUp(key, edit, owner.account));
        toast.success('Power-up saved.');
      }
      if (editing === key) editing = null;
    });
  }

  function flip(p: DashPowerUp, change: DashPowerUpSwitch) {
    void hold(p.id, async () => put(await dashIpc.switchPowerUp(p.id, change, owner.account)));
  }

  function remove(p: DashPowerUp) {
    void hold(p.id, async () => {
      await dashIpc.deletePowerUp(p.id, owner.account);
      list = rows.filter((x) => x.id !== p.id);
      toast.success('Power-up deleted.');
    });
  }

  function menu(e: MouseEvent, p: DashPowerUp) {
    openMenuAt(e, [
      p.paused
        ? { label: 'Resume', icon: 'play', note: 'Viewers can use it again.', run: () => flip(p, { kind: 'paused', on: false }) }
        : { label: 'Pause', icon: 'pause', disabled: !p.enabled, note: p.enabled ? 'Viewers see it but can’t use it.' : 'The Power-up is off.', run: () => flip(p, { kind: 'paused', on: true }) },
      { label: 'Edit', icon: 'pencil', run: () => (editing = p.id) },
      'separator',
      { label: 'Delete Power-up', icon: 'trash', danger: true, confirm: 'Click to delete', run: () => remove(p) },
    ]);
  }

  function toggleNew() {
    editing = editing === 'new' ? null : 'new';
  }
</script>

<Card title="Power-ups" flush>
  {#snippet tools()}
    <IconButton icon="refresh" label="Refresh" size={14} disabled={loading} onclick={() => void load()} />
    {#if list && can}
      <IconButton icon="plus" label="New Power-up" size={14} disabled={full && editing !== 'new'} active={editing === 'new'} toggle onclick={toggleNew} />
    {/if}
  {/snippet}
  {#if loading && !list}
    <Loading rows={4} label="Loading Power-ups" />
  {:else if failed && !list}
    <SmProblem text={failed} onretry={() => void load()} />
  {:else}
    <div class="top">
      <p class="note">{formatNumber(rows.length)} of {MAX_POWER_UPS}. Custom Power-ups are in Twitch’s open beta; Twitch only lets the app that made one change it.</p>
      {#if !can}<p class="note"><NeedsSignIn kind="helix" account={id} text="Making and changing Power-ups needs it." /></p>{/if}
    </div>
    {#if editing === 'new'}
      <div class="new"><PowerUpForm start={blank()} editing={false} busy={isBusy('new')} onsave={save} oncancel={() => (editing = null)} /></div>
    {/if}
    {#if !rows.length && editing !== 'new'}
      <EmptyState icon="bits" text="No Custom Power-ups yet.">
        {#if can}<Button small icon="plus" onclick={toggleNew}>New Power-up</Button>{/if}
      </EmptyState>
    {/if}
    <ul class="list">
      {#each rows as p (p.id)}
        {@const f = facts(p)}
        <li class:off={!p.enabled}>
          {#if editing === p.id}
            <PowerUpForm start={toEdit(p)} editing busy={isBusy(p.id)} onsave={save} oncancel={() => ((editing = null), focusBack(p.id))} />
          {:else}
            <div class="row">
              <span class="icon" style:background={p.color || 'var(--surface-hover)'}>
                {#if p.image}<img src={p.image} alt="" />{/if}
              </span>
              <div class="main">
                <div class="head">
                  <span class="title">{p.title}</span>
                  <span class="cost"><Icon name="bits" size={11} />{formatNumber(p.bits)}</span>
                </div>
                {#if p.prompt}<p class="prompt">{p.prompt}</p>{/if}
                {#if f.length}
                  <p class="facts">{#each f as x, i (x)}{i ? ' · ' : ''}{#if x === 'Paused'}<span class="paused">Paused, can’t be used</span>{:else}{x}{/if}{/each}</p>
                {/if}
              </div>
              {#if can}
                <span class="acts">
                  <Toggle label="Enabled" checked={p.enabled} disabled={isBusy(p.id)} onchange={(on) => flip(p, { kind: 'enabled', on })} />
                  <span class="more" data-back={p.id}><IconButton icon="more" label="More for {p.title}" size={14} disabled={isBusy(p.id)} onclick={(e) => menu(e, p)} /></span>
                </span>
              {/if}
            </div>
          {/if}
        </li>
      {/each}
    </ul>
    {#if failed}<p class="note bad pad">{failed}</p>{/if}
  {/if}
</Card>

<style>
  .top {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 8px 12px 0;
  }
  .note {
    margin: 0;
    color: var(--muted);
    font-size: 0.78rem;
    overflow-wrap: anywhere;
  }
  .bad {
    color: var(--red);
  }
  .pad {
    padding: 4px 12px;
  }
  .new {
    padding: 8px;
  }
  .list {
    margin: 0;
    padding: 4px;
    list-style: none;
    display: flex;
    flex-direction: column;
  }
  li {
    padding: 6px;
    border-radius: var(--r-inner-3);
  }
  li:hover {
    background: var(--row-hover);
  }
  .row {
    display: flex;
    align-items: flex-start;
    gap: 8px;
  }
  li.off .icon,
  li.off .main {
    opacity: 0.55;
  }
  .icon {
    flex: none;
    width: 28px;
    height: 28px;
    display: grid;
    place-items: center;
    border-radius: var(--r-inner-3);
  }
  .icon img {
    width: 20px;
    height: 20px;
  }
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .head {
    display: flex;
    align-items: baseline;
    gap: 8px;
    font-size: 0.85rem;
  }
  .title {
    flex: 1;
    min-width: 0;
    font-weight: 600;
    overflow-wrap: break-word;
  }
  .cost {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 3px;
    color: var(--muted);
    font-size: 0.8rem;
    font-variant-numeric: tabular-nums;
  }
  .prompt,
  .facts {
    margin: 0;
    font-size: 0.75rem;
    color: var(--muted);
    overflow-wrap: anywhere;
  }
  .facts {
    color: var(--dim);
  }
  .paused {
    color: var(--text);
    font-weight: 600;
  }
  .acts {
    display: flex;
    align-items: center;
    gap: 2px;
    flex: none;
  }
  .more {
    display: flex;
  }
</style>
