<!-- V114-20 Dashboard › Content › Schedule: your planned streams (the next 25), add, change,
     skip one or delete one, and vacation with its dates. Times are in your own time zone.
     Twitch's schedule API, `channel:manage:schedule`: without it the list still reads and the
     buttons say what's missing. -->
<script lang="ts">
  import Button from '../../components/Button.svelte';
  import EmptyState from '../../components/EmptyState.svelte';
  import IconButton from '../../components/IconButton.svelte';
  import Loading from '../../components/Loading.svelte';
  import { openMenuAt } from '../../components/menu.svelte';
  import NeedsSignIn from '../../components/NeedsSignIn.svelte';
  import Card from '../../components/PanelCard.svelte';
  import type { DashSchedule } from '../../ipc/bindings/DashSchedule';
  import type { DashSegment } from '../../ipc/bindings/DashSegment';
  import { dashIpc } from '../../ipc/dashboard';
  import { accounts } from '../../lib/accounts.svelte';
  import { errorText } from '../../lib/errors';
  import { toast } from '../../lib/toast.svelte';
  import { focusIn, onEscape } from '../streammanager/onEscape';
  import { useOwner } from '../streammanager/owner';
  import SmProblem from '../streammanager/SmProblem.svelte';
  import { hasScope, SCHEDULE_SCOPE } from './scope';
  import SegmentForm from './SegmentForm.svelte';
  import {
    blankForm,
    changed,
    formOf,
    localZone,
    type SegmentForm as Form,
    startText,
    toEdit,
    vacationBoxes,
    vacationEdit,
    whenText,
  } from './schedule';

  const owner = useOwner();
  const id = $derived(owner.account ?? owner.who?.accountId ?? null);
  const can = $derived(hasScope(accounts.list.find((a) => a.userId === id), SCHEDULE_SCOPE));
  const zone = localZone();

  let data = $state<DashSchedule | null>(null);
  let loading = $state(true);
  let failed = $state('');
  /** `new`, a segment id being edited, or null. */
  let editing = $state<string | null>(null);
  let busy = $state(false);
  let vacationOpen = $state(false);
  let from = $state('');
  let to = $state('');
  let vacationNote = $state('');

  const segments = $derived(data?.segments ?? []);
  const vacation = $derived(data?.vacation ?? null);

  /** Only the newest read lands. */
  let seq = 0;
  async function load() {
    const mine = ++seq;
    loading = true;
    try {
      const s = await dashIpc.schedule(owner.account);
      if (mine !== seq) return;
      data = s;
      failed = '';
    } catch (e) {
      if (mine !== seq) return;
      failed = errorText(e);
      if (data) toast.error(failed);
    } finally {
      if (mine === seq) loading = false;
    }
  }
  void load();

  /** One write, the list read again after it. */
  async function write(run: () => Promise<void>, done: string): Promise<boolean> {
    if (busy) return false;
    busy = true;
    try {
      await run();
      toast.success(done);
      await load();
      return true;
    } catch (e) {
      toast.error(errorText(e));
      return false;
    } finally {
      busy = false;
    }
  }

  async function save(form: Form, was: DashSegment | null) {
    const edit = toEdit(form, zone, was);
    if (was && !changed(edit)) {
      editing = null;
      return;
    }
    const ok = await write(
      () => (was ? dashIpc.updateSegment(was.id, edit, owner.account) : dashIpc.createSegment(edit, owner.account)),
      was ? 'Stream saved.' : 'Stream added.',
    );
    if (ok) editing = null;
  }

  const skipped = (s: DashSegment) => Boolean(s.canceledUntil);

  function menu(e: MouseEvent, s: DashSegment) {
    const lock = can ? null : 'helix';
    openMenuAt(e, [
      { label: 'Edit', icon: 'pencil', lock, lockAccount: id, run: () => (editing = s.id) },
      skipped(s)
        ? { label: 'Bring back', icon: 'undo', lock, lockAccount: id, run: () => void write(() => dashIpc.updateSegment(s.id, patchCancel(false), owner.account), 'Stream is back.') }
        : { label: 'Skip this stream', icon: 'ban', lock, lockAccount: id, note: 'It stays on the schedule, marked as skipped.', run: () => void write(() => dashIpc.updateSegment(s.id, patchCancel(true), owner.account), 'Stream skipped.') },
      'separator',
      {
        label: s.isRecurring ? 'Delete every week' : 'Delete stream',
        icon: 'trash',
        danger: true,
        lock,
        lockAccount: id,
        confirm: 'Click to delete',
        run: () => void write(() => dashIpc.deleteSegment(s.id, owner.account), 'Stream deleted.'),
      },
    ]);
  }

  const patchCancel = (on: boolean) => ({ title: null, categoryId: null, startTime: null, timezone: null, duration: null, isRecurring: null, isCanceled: on });

  function openVacation() {
    const b = vacation ? vacationBoxes(vacation) : null;
    from = b?.from ?? '';
    to = b?.to ?? '';
    vacationNote = '';
    vacationOpen = true;
  }

  async function saveVacation() {
    const v = vacationEdit(from, to, zone);
    if (typeof v === 'string') {
      vacationNote = v;
      return;
    }
    vacationNote = '';
    if (await write(() => dashIpc.vacation(v, owner.account), 'Vacation set.')) vacationOpen = false;
  }

  function endVacation() {
    void write(() => dashIpc.vacation(null, owner.account), 'Vacation is off.').then((ok) => ok && (vacationOpen = false));
  }

  function toggleNew() {
    editing = editing === 'new' ? null : 'new';
  }
</script>

<Card title="Schedule" flush>
  {#snippet tools()}
    <IconButton icon="refresh" label="Refresh" size={14} disabled={loading} onclick={() => void load()} />
    {#if data && can}
      <IconButton icon="plus" label="New stream" size={14} active={editing === 'new'} toggle onclick={toggleNew} />
    {/if}
  {/snippet}
  {#if loading && !data}
    <Loading rows={5} label="Loading the schedule" />
  {:else if failed && !data}
    <SmProblem text={failed} onretry={() => void load()} />
  {:else}
    <div class="top">
      <p class="note">Times are in your time zone, {zone}. Showing the next 25 streams.</p>
      {#if !can}<p class="note"><NeedsSignIn kind="helix" account={id} text="Changing the schedule needs it." /></p>{/if}
    </div>
    <section class="vac" aria-label="Vacation">
      {#if vacationOpen}
        <form
          class="vform"
          use:onEscape={() => (vacationOpen = false)}
          onsubmit={(e) => {
            e.preventDefault();
            void saveVacation();
          }}
        >
          <span class="label">Vacation</span>
          <input class="field day" placeholder="2026/12/20" aria-label="First day, year/month/day" bind:value={from} use:focusIn />
          <span class="to">to</span>
          <input class="field day" placeholder="2026/12/27" aria-label="Last day, year/month/day" bind:value={to} />
          <Button small variant="primary" type="submit" disabled={busy}>Save</Button>
          <Button small variant="ghost" onclick={() => (vacationOpen = false)}>Cancel</Button>
          {#if vacationNote}<span class="bad">{vacationNote}</span>{/if}
        </form>
      {:else if vacation}
        <span class="label">Vacation</span>
        <span class="range">{vacationBoxes(vacation).from} to {vacationBoxes(vacation).to}</span>
        {#if can}
          <Button small variant="link" onclick={openVacation}>Change</Button>
          <Button small variant="link" disabled={busy} onclick={endVacation}>Turn off</Button>
        {/if}
      {:else}
        <span class="label">Vacation</span>
        <span class="range dim">Off</span>
        {#if can}<Button small variant="link" onclick={openVacation}>Set dates</Button>{/if}
      {/if}
    </section>
    {#if editing === 'new'}
      <div class="new"><SegmentForm start={blankForm()} categoryName="" editing={false} {zone} account={owner.account} {busy} onsave={(f) => void save(f, null)} oncancel={() => (editing = null)} /></div>
    {/if}
    {#if !segments.length && editing !== 'new'}
      <EmptyState icon="clock" text="Nothing planned yet.">
        {#if can}<Button small icon="plus" onclick={toggleNew}>New stream</Button>{/if}
      </EmptyState>
    {/if}
    <ul class="list">
      {#each segments as s (s.id)}
        <li class:off={skipped(s)}>
          {#if editing === s.id}
            <SegmentForm start={formOf(s)} categoryName={s.category?.name ?? ''} editing {zone} account={owner.account} {busy} onsave={(f) => void save(f, s)} oncancel={() => (editing = null)} />
          {:else}
            <div class="row">
              <div class="main">
                <span class="when">{whenText(s)}</span>
                <span class="title">{s.title || 'Untitled'}</span>
                <span class="facts">
                  {#if s.category}{s.category.name}{:else}No category{/if}{#if s.isRecurring} · Every week{/if}{#if skipped(s)} · <span class="skip">Skipped until {startText(s.canceledUntil ?? '')}</span>{/if}
                </span>
              </div>
              <span class="more" data-back={s.id}><IconButton icon="more" label="More for {s.title || 'this stream'}" size={14} disabled={busy} onclick={(e) => menu(e, s)} /></span>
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
  .pad {
    padding: 4px 12px;
  }
  .bad {
    color: var(--red);
    font-size: 0.8rem;
  }
  .vac {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 10px;
    margin: 8px;
    padding: 6px 10px;
    border: 1px solid var(--border);
    border-radius: var(--r-control);
    font-size: 0.85rem;
  }
  .vform {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 8px;
    width: 100%;
  }
  .label {
    font-weight: 600;
  }
  .range {
    font-variant-numeric: tabular-nums;
  }
  .dim,
  .to {
    color: var(--muted);
  }
  .day {
    width: 120px;
  }
  .new {
    padding: 0 8px 8px;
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
  li.off .main {
    opacity: 0.6;
  }
  .row {
    display: flex;
    align-items: flex-start;
    gap: 8px;
  }
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .when {
    font-size: 0.78rem;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .title {
    font-size: 0.88rem;
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  .facts {
    color: var(--dim);
    font-size: 0.75rem;
    overflow-wrap: anywhere;
  }
  .skip {
    color: var(--text);
    font-weight: 600;
  }
  .more {
    display: flex;
    flex: none;
  }
</style>
