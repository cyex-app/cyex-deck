<!-- 1.35 Run an ad, see when the next scheduled one comes and snooze it. Ads only run
     while live; running one takes a second click. D5 The schedule's settings (sign-in with
     a code): on or off, how long, how often, a reminder before each. D7 Changes on
     Twitch's side show at once. -->
<script lang="ts">
  import Button from '../../components/Button.svelte';
  import IconButton from '../../components/IconButton.svelte';
  import { openMenuAt } from '../../components/menu.svelte';
  import Segmented from '../../components/Segmented.svelte';
  import Toggle from '../../components/Toggle.svelte';
  import type { AdSchedule } from '../../ipc/bindings/AdSchedule';
  import type { SmAdEdit } from '../../ipc/bindings/SmAdEdit';
  import type { SmAdSettings } from '../../ipc/bindings/SmAdSettings';
  import { smIpc } from '../../ipc/streammanager';
  import { ago, formatDuration, formatSecs } from '../../lib/format';
  import { settings } from '../../lib/settings.svelte';
  import NeedsSignIn from '../../components/NeedsSignIn.svelte';
  import { accounts } from '../../lib/accounts.svelte';
  import { useOwner } from './owner';
  import { everyShown } from '../../lib/awake';
  import { toast } from '../../lib/toast.svelte';
  import Card from '../../components/PanelCard.svelte';
  import ConfirmButton from '../../components/ConfirmButton.svelte';
  import { adIn, adIntervals, adLengths } from './logic';
  import { sm } from './streammanager.svelte';
  import { errorText } from '../../lib/errors';
  import Select from '../../components/Select.svelte';

  /** V110-M23 Your ad lengths and default (Settings > Moderation). */
  const LENGTHS = $derived(settings.v.chat.adPresets.map((v) => ({ value: v, label: formatSecs(v) })));

  let length = $state(settings.v.chat.adLength);
  let schedule = $state<AdSchedule | null>(null);
  let adSet = $state<SmAdSettings | null>(null);
  /** D5 Minutes before an ad for the reminder. */
  const REMINDERS = [1, 2, 3, 5, 10, 15, 20];
  let now = $state(Date.now());
  let busy = $state(false);

  const owner = useOwner();
  const who = $derived(owner.who?.accountId ?? owner.account);
  const live = $derived(sm.stats?.live ?? false);
  const next = $derived(schedule ? adIn(schedule.nextAdAt, now) : null);
  /** V114-17 When the last ad ran; a minute-level read, so it only moves with `now`'s tick. */
  const last = $derived(schedule && Date.parse(schedule.lastAdAt) > 0 ? ago(Date.parse(schedule.lastAdAt), now, true) : null);

  function load() {
    smIpc
      .adSchedule()
      .then((s) => (schedule = s))
      .catch(() => (schedule = null));
    smIpc
      .adSettings()
      .then((s) => (adSet = s))
      .catch(() => (adSet = null));
  }

  $effect(() => {
    const off = smIpc.onAds(load);
    return () => void off.then((f) => f());
  });

  /** D5 Shows one change at once and saves it; a refusal reads Twitch's settings again. */
  function save(edit: SmAdEdit) {
    if (adSet) {
      const s = adSet;
      adSet = {
        ...s,
        enabled: edit.enabled ?? s.enabled,
        duration: { ...s.duration, value: edit.duration ?? s.duration.value },
        interval: { ...s.interval, value: edit.interval ?? s.interval.value },
        reminder: edit.reminder ?? s.reminder,
        reminderSecs: edit.reminderSecs ?? s.reminderSecs,
      };
    }
    smIpc.setAdSettings(edit).catch((e) => {
      toast.error(errorText(e));
      load();
    });
  }

  // Read again when going live or offline.
  $effect(() => {
    void live;
    load();
  });

  $effect(() => {
    // V110-F84 Not while the window is hidden.
    return everyShown(() => (now = Date.now()), 1000);
  });

  function run() {
    busy = true;
    smIpc
      .commercial(length)
      .then((got) => {
        toast.success(`Ad running (${got}s).`);
        load();
      })
      .catch((e) => toast.error(errorText(e)))
      .finally(() => (busy = false));
  }

  function snooze() {
    busy = true;
    smIpc
      .snooze()
      .then(() => {
        toast.success('Next ad pushed back.');
        load();
      })
      .catch((e) => toast.error(errorText(e)))
      .finally(() => (busy = false));
  }
</script>

<Card title="Ads">
  <!-- G1 All five lengths fit side by side only on a wide card; a narrow one gets a list. -->
  <div class="line">
    <span class="wide-only"><Segmented label="Ad length" options={LENGTHS} value={length} onchange={(v) => (length = v)} /></span>
    <span class="narrow-only">
      <Select
        label="Ad length"
        width="100%"
        value={String(length)}
        options={LENGTHS.map((o) => ({ value: String(o.value), label: o.label }))}
        onchange={(v) => (length = Number(v))}
      />
    </span>
  </div>
  <div class="line">
    <ConfirmButton
      label="Run ad"
      confirm={`Click to run a ${length}s ad`}
      disabled={!live || busy}
      onconfirm={run}
    />
  </div>
  {#if !live}
    <p class="note">Ads run only while you’re live.</p>
  {:else if schedule}
    <dl>
      <div>
        <dt>Next ad</dt>
        <dd>{next == null ? 'None scheduled' : next === 0 ? 'Now' : `in ${formatDuration(next)}`}</dd>
      </div>
      <div><dt>Last ad</dt><dd>{last ?? 'None yet'}</dd></div>
      {#if schedule.duration}<div><dt>Length</dt><dd>{formatSecs(schedule.duration)}</dd></div>{/if}
      {#if schedule.prerollFreeTime}<div><dt>Pre-roll free</dt><dd>{formatSecs(schedule.prerollFreeTime)}</dd></div>{/if}
      <div><dt>Snoozes left</dt><dd>{schedule.snoozeCount}</dd></div>
    </dl>
    <div class="line">
      <span class="wide-only">
        <Button small disabled={busy || schedule.snoozeCount === 0 || next == null} onclick={snooze}>Snooze 5m</Button>
      </span>
      <span class="narrow-only">
        <IconButton
          icon="more"
          label="More"
          size={14}
          onclick={(e) =>
            openMenuAt(e, [
              { label: 'Snooze 5m', icon: 'clock', disabled: busy || schedule!.snoozeCount === 0 || next == null, run: snooze },
            ])}
        />
      </span>
    </div>
  {/if}
  {#if adSet}
    {@const s = adSet}
    <div class="line">
      <Toggle label="Scheduled ads" checked={s.enabled} onchange={(v) => save({ enabled: v })} />
      <span>Scheduled ads</span>
    </div>
    {#if s.enabled}
      <div class="line">
        <Select
          label="Ad length"
          width="110px"
          value={String(s.duration.value)}
          options={adLengths(s.duration.min, s.duration.max, s.duration.value).map((v) => ({ value: String(v), label: `${formatSecs(v)} ads` }))}
          onchange={(v) => save({ duration: Number(v) })}
        />
        <Select
          label="How often"
          width="130px"
          value={String(s.interval.value)}
          options={adIntervals(s.interval.min, s.interval.max, s.interval.value).map((v) => ({ value: String(v), label: `every ${formatSecs(v)}` }))}
          onchange={(v) => save({ interval: Number(v) })}
        />
      </div>
      <div class="line">
        <Toggle label="Remind me" checked={s.reminder} onchange={(v) => save({ reminder: v })} />
        <span>Remind me</span>
        {#if s.reminder}
          <Select
            label="How long before"
            width="130px"
            value={String(s.reminderSecs)}
            options={REMINDERS.map((m) => m * 60)
              .filter((v) => !s.reminderMax || v <= s.reminderMax)
              .map((v) => ({ value: String(v), label: `${formatSecs(v)} before` }))}
            onchange={(v) => save({ reminderSecs: Number(v) })}
          />
        {/if}
      </div>
    {/if}
  {:else if !accounts.hasGql(who ?? undefined)}
    <!-- V111-47 Twitch's ad schedule settings are read over the extra features. -->
    <NeedsSignIn kind="gql" account={who} text="The ad schedule's settings need it." />
  {/if}
</Card>

<style>
  dl {
    margin: 0;
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 2px 12px;
    font-size: 0.82rem;
  }
  dl div {
    display: contents;
  }
  dt {
    color: var(--dim);
  }
  dd {
    margin: 0;
    font-variant-numeric: tabular-nums;
  }
</style>
