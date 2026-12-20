<!-- 1.35 Start a prediction, lock betting, pay out the winning side or refund everyone.
     Paying out and refunding take a second click. Live state comes from the chat's vote
     watcher; the actions go GQL first, Helix otherwise (D30). V110-N13 Also on a channel
     `account` moderates (the mod view, `/prediction`), GQL only there; without Affiliate
     (no channel points) it says so instead of the form. -->
<script lang="ts">
  import Button from '../../components/Button.svelte';
  import type { SmPredictionEnd } from '../../ipc/bindings/SmPredictionEnd';
  import { formatDuration, formatNumber } from '../../lib/format';
  import { everyShown } from '../../lib/awake';
  import { toast } from '../../lib/toast.svelte';
  import { predictionLeft, votes } from '../chat/votes.svelte';
  import Card from '../../components/PanelCard.svelte';
  import ConfirmButton from '../../components/ConfirmButton.svelte';
  import { shares } from './logic';
  import { errorText } from '../../lib/errors';
  import Select from '../../components/Select.svelte';
  import IconButton from '../../components/IconButton.svelte';
  import { openMenuAt } from '../../components/menu.svelte';
  import EmptyState from '../../components/EmptyState.svelte';
  import { channelVotesAllowed, voteCalls } from './voteCalls';
  import { firstEmpty, NOT_ALLOWED } from './voteGate';

  const WINDOWS = [30, 60, 120, 300, 600, 1800];

  interface Props {
    login: string;
    /** V110-N13 A channel this account moderates; unset: the stream manager's own. */
    account?: string | null;
    /** V110-N13 `/prediction question`: filled in. */
    question?: string;
    /** V110-N13 Focus the first empty field once the form shows. */
    autofocus?: boolean;
  }

  let { login, account = null, question = '', autofocus = false }: Props = $props();

  // svelte-ignore state_referenced_locally
  let title = $state(question.slice(0, 45));
  let outcomes = $state(['', '']);
  let betWindow = $state(120);
  let busy = $state(false);
  let now = $state(Date.now());

  const calls = $derived(voteCalls(login, account));
  $effect(() => calls.watch());
  /** V110-N13 Affiliate or Partner; `null` unknown (the form stays). */
  let allowed = $state<boolean | null>(null);
  $effect(() => {
    const l = login;
    allowed = null;
    void channelVotesAllowed(l).then((a) => l === login && (allowed = a));
  });
  let fields: HTMLInputElement[] = $state([]);
  let focused = false;
  $effect(() => {
    if (!autofocus || focused || open || allowed === false || !fields[0]) return;
    focused = true;
    fields[firstEmpty([title, ...outcomes])]?.focus();
  });
  $effect(() => {
    // V110-F84 Not while the window is hidden.
    return everyShown(() => (now = Date.now()), 1000);
  });

  const v = $derived(votes.byChannel.get(login));
  const p = $derived(v?.prediction ?? null);
  const open = $derived(p && ['ACTIVE', 'LOCKED', 'RESOLVE_PENDING', 'CANCEL_PENDING'].includes(p.status));
  const left = $derived(v ? predictionLeft(v, now) : 0);
  const pcts = $derived(p ? shares(p.outcomes.map((o) => o.points)) : []);
  const ready = $derived(!!title.trim() && outcomes.filter((o) => o.trim()).length >= 2);

  function start() {
    busy = true;
    calls
      .createPrediction({ title, outcomes, window: betWindow })
      .then(() => {
        title = '';
        outcomes = ['', ''];
        toast.success('Prediction started.');
        votes.watch(login);
      })
      .catch((e) => toast.error(errorText(e)))
      .finally(() => (busy = false));
  }

  function end(how: SmPredictionEnd, done: string) {
    if (!p) return;
    busy = true;
    calls
      .endPrediction(p.id, how)
      .then(() => {
        toast.success(done);
        votes.watch(login);
      })
      .catch((e) => toast.error(errorText(e)))
      .finally(() => (busy = false));
  }

  const STATUS: Record<string, string> = {
    LOCKED: 'Betting closed. Pick the winner.',
    RESOLVE_PENDING: 'Paying out…',
    CANCEL_PENDING: 'Refunding…',
    RESOLVED: 'Paid out.',
    CANCELED: 'Refunded.',
  };
</script>

<Card title="Prediction">
  {#if p && open}
    <p class="q">{p.title}</p>
    <p class="note">{p.status === 'ACTIVE' ? `Betting closes in ${formatDuration(left)}` : STATUS[p.status]}</p>
    <ul class="outcomes">
      {#each p.outcomes as o, i (o.id)}
        <li class:blue={i === 0} class:pink={i === 1 && p.outcomes.length === 2}>
          <div class="top">
            <span class="name">{o.title}</span>
            <span class="pct">{pcts[i]} %</span>
          </div>
          <div class="sub">
            {formatNumber(o.points)} points · {formatNumber(o.users)} people
          </div>
          {#if p.status === 'LOCKED'}
            <ConfirmButton
              label="Winner"
              confirm="Click to pay out"
              disabled={busy}
              onconfirm={() => end({ kind: 'resolve', winner: o.id }, `Paid out ${o.title}.`)}
            />
          {/if}
        </li>
      {/each}
    </ul>
    <div class="line">
      {#if p.status === 'ACTIVE'}
        <Button small disabled={busy} onclick={() => end({ kind: 'lock' }, 'Betting closed.')}>Close betting</Button>
      {/if}
      {#if p.status === 'ACTIVE' || p.status === 'LOCKED'}
        <span class="wide-only">
          <ConfirmButton
            label="Refund everyone"
            confirm="Click to refund"
            variant="ghost"
            disabled={busy}
            onconfirm={() => end({ kind: 'cancel' }, 'Refunded.')}
          />
        </span>
        <span class="narrow-only">
          <IconButton
            icon="more"
            label="More"
            size={14}
            disabled={busy}
            onclick={(e) =>
              // V108-F55 One item with the menus' confirm bubble, not a submenu of one.
              openMenuAt(e, [
                { label: 'Refund everyone', icon: 'undo', danger: true, confirm: 'Click to refund', run: () => end({ kind: 'cancel' }, 'Refunded.') },
              ])}
          />
        </span>
      {/if}
    </div>
  {:else if allowed === false}
    <EmptyState icon="star" text={NOT_ALLOWED.prediction} />
  {:else}
    {#if p}<p class="note">Last one: {p.title} · {STATUS[p.status] ?? p.status}</p>{/if}
    <input class="field" placeholder="Question" maxlength="45" bind:value={title} bind:this={fields[0]} />
    {#each outcomes as _, i (i)}
      <div class="line">
        <input class="field grow" placeholder="Outcome {i + 1}" maxlength="25" bind:value={outcomes[i]} bind:this={fields[i + 1]} />
        {#if outcomes.length > 2}
          <IconButton icon="x" label="Remove outcome" size={14} onclick={() => (outcomes = outcomes.filter((_, j) => j !== i))} />
        {/if}
      </div>
    {/each}
    <div class="line">
      {#if outcomes.length < 10}
        <Button small variant="link" onclick={() => (outcomes = [...outcomes, ''])}>Add an outcome</Button>
      {/if}
      <span class="grow"></span>
      <span class="note">Betting open</span>
      <Select
        label="Betting open"
        width="110px"
        value={String(betWindow)}
        options={WINDOWS.map((w) => ({ value: String(w), label: formatDuration(w) }))}
        onchange={(v) => (betWindow = Number(v))}
      />
    </div>
  {/if}
  {#snippet foot()}
    {#if !open && allowed !== false}
      <Button small variant="primary" disabled={!ready || busy} onclick={start}>Start prediction</Button>
    {/if}
  {/snippet}
</Card>

<style>
  .q {
    margin: 0;
    font-weight: 700;
  }
  .outcomes {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .outcomes li {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 6px 8px;
    background: var(--bg);
    border-radius: var(--r-inner-3);
  }
  /* V113-09 The outcome colour is a dot before the name, not a side bar. */
  .outcomes li.blue {
    --dot: var(--cyan);
  }
  .outcomes li.pink {
    --dot: var(--twitch);
  }
  .outcomes li.blue .name::before,
  .outcomes li.pink .name::before {
    content: '';
    display: inline-block;
    width: 7px;
    height: 7px;
    margin-right: 6px;
    vertical-align: 0.1em;
    border-radius: 50%;
    background: var(--dot);
  }
  .top {
    display: flex;
    gap: 8px;
    font-size: 0.85rem;
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
    font-weight: 600;
  }
  .pct,
  .sub {
    font-variant-numeric: tabular-nums;
  }
  .sub {
    font-size: 0.76rem;
    color: var(--muted);
  }
  .grow {
    flex: 1;
  }
</style>
