<!-- Miner settings (08): what goes first, what it claims, watching in the app (W1),
     community goals (W2), sitting in chats, and prediction bets (off by default). The
     channels themselves are in the miner. -->
<script lang="ts">
  import SectionHead from '../SectionHead.svelte';
  import Checkbox from '../../../components/Checkbox.svelte';
  import IconButton from '../../../components/IconButton.svelte';
  import Row from '../../../components/Row.svelte';
  import Segmented from '../../../components/Segmented.svelte';
  import Toggle from '../../../components/Toggle.svelte';
  import type { Bets } from '../../../ipc/bindings/Bets';
  import type { ChatPresence } from '../../../ipc/bindings/ChatPresence';
  import type { DelayMode } from '../../../ipc/bindings/DelayMode';
  import type { FilterBy } from '../../../ipc/bindings/FilterBy';
  import type { FilterCmp } from '../../../ipc/bindings/FilterCmp';
  import type { Miner } from '../../../ipc/bindings/Miner';
  import type { MinerRule } from '../../../ipc/bindings/MinerRule';
  import { betExample } from '../../miner/betExample';
  import { LOCK_HINT, lockedOn, ruleRows } from '../../miner/watchRules';
  import type { Strategy } from '../../../ipc/bindings/Strategy';
  import { settings } from '../../../lib/settings.svelte';
  import Select from '../../../components/Select.svelte';
  import NumberField from '../../../components/NumberField.svelte';

  const m = $derived(settings.v.miner);
  const b = $derived(m.bets);
  const save = (patch: Partial<Miner>) => void settings.patch('miner', patch);
  const bet = (patch: Partial<Bets>) => save({ bets: { ...b, ...patch } });
  // V110-U68 Badges: the miner's own picks live in the Miner view; these are the two switches.
  const badges = $derived(m.badges);
  const badge = (patch: Partial<typeof badges>) => save({ badges: { ...badges, ...patch } });

  // V114-47 The rule names and the list as shown come from watchRules.ts.
  const rules = $derived(ruleRows(m.order));

  function toggleRule(v: MinerRule, on: boolean) {
    save({ order: on ? [...m.order, v] : m.order.filter((x) => x !== v) });
  }

  function moveRule(v: MinerRule, by: number) {
    const order = [...m.order];
    const at = order.indexOf(v);
    const to = at + by;
    if (at < 0 || to < 0 || to >= order.length) return;
    [order[at], order[to]] = [order[to], order[at]];
    save({ order });
  }

  const PRESENCE: { value: ChatPresence; label: string }[] = [
    { value: 'never', label: 'Never' },
    { value: 'live', label: 'While live' },
    { value: 'always', label: 'Always' },
  ];
  const STRATEGIES: { value: Strategy; label: string }[] = [
    { value: 'smart', label: 'Most voters, unless it’s close' },
    { value: 'mostVoted', label: 'Most voters' },
    { value: 'highOdds', label: 'Best payout' },
    { value: 'mostPoints', label: 'Most points' },
    { value: 'smartMoney', label: 'Where the biggest bet is' },
    { value: 'outcome', label: 'Always the same side' },
    { value: 'underdog', label: 'Underdog' },
  ];
  const DELAYS: { value: DelayMode; label: string }[] = [
    { value: 'beforeEnd', label: 'Seconds before it closes' },
    { value: 'afterStart', label: 'Seconds after it opens' },
    { value: 'percent', label: 'Percent of the way in' },
  ];
  const FILTERS: { value: FilterBy; label: string }[] = [
    { value: 'none', label: 'Always bet' },
    { value: 'totalUsers', label: 'Voters in total' },
    { value: 'totalPoints', label: 'Points in total' },
    { value: 'chosenUsers', label: 'Voters on that side' },
    { value: 'chosenPoints', label: 'Points on that side' },
    { value: 'odds', label: 'Payout of that side' },
    { value: 'topPoints', label: 'Biggest bet on that side' },
  ];
  const CMPS: { value: FilterCmp; label: string }[] = [
    { value: 'above', label: 'is above' },
    { value: 'atLeast', label: 'is at least' },
    { value: 'below', label: 'is below' },
    { value: 'atMost', label: 'is at most' },
  ];

</script>

<SectionHead title="Miner" level={2} page="miner" />

<SectionHead title="What goes first" setting="miner.order" />
<p class="note">
  Twitch counts two channels at a time. These rules decide which, the first one ticked first. Star channels in the miner to use Starred channels.
</p>
{#each rules as { rule: r, on } (r.value)}
  {@const locked = on && lockedOn(m.order, m.fillSlots, r.value)}
  <div class="rule" class:off={!on}>
    <Checkbox label={r.label} hint={locked ? LOCK_HINT : undefined} disabled={locked} checked={on} onchange={(v) => toggleRule(r.value, v)} />
    <span class="hint">{r.hint}</span>
    <!-- P6 The arrows keep their room when a rule is off, so rows don't jump. -->
    <span class="arrows" class:gone={!on} inert={!on}>
      <!-- v1.07 T4: no Earlier on the top rule, no Later on the last one. -->
      <IconButton icon="chevronUp" label="Earlier" hint="Rules higher up win." size={14} disabled={m.order[0] === r.value} onclick={() => moveRule(r.value, -1)} />
      <IconButton icon="chevronDown" label="Later" size={14} disabled={m.order[m.order.length - 1] === r.value} onclick={() => moveRule(r.value, 1)} />
    </span>
  </div>
{/each}
<Row setting="miner.fillSlots" label="Fill empty slots" hint="Free slots go to the next live channels in your list">
  <Toggle label="Fill empty slots" checked={m.fillSlots} onchange={(fillSlots) => save({ fillSlots })} />
</Row>

<SectionHead title="Badges">Watch-time badges that Twitch hands out in campaigns. The Miner view shows each one.</SectionHead>
<Row setting="miner.badges.auto" label="Earn badges on their own" hint="Picks every badge that is open. Off: tick the ones you want in the Miner view. A badge goes before the starred ones.">
  <Toggle label="Earn badges on their own" checked={badges.auto} onchange={(auto) => badge({ auto })} />
</Row>
<Row setting="miner.badges.findChannels" label="Find channels for badges" hint="Watches up to 10 channels per badge outside your list, never added to it.">
  <Toggle label="Find channels for badges" checked={badges.findChannels} onchange={(findChannels) => badge({ findChannels })} />
</Row>

<SectionHead title="Claims">Bonus chests the miner picks up for you.</SectionHead>
<Row setting="miner.claimInTabs" label="Bonus chests in open tabs" hint="With each tab’s account, not only in mined channels.">
  <Toggle label="Bonus chests in open tabs" checked={m.claimInTabs} onchange={(v) => save({ claimInTabs: v })} />
</Row>
<Row setting="miner.claimMoments" label="Moments" hint="Picks up the bonus when a Moment shows up.">
  <Toggle label="Moments" checked={m.claimMoments} onchange={(v) => save({ claimMoments: v })} />
</Row>
<Row setting="miner.joinRaids" label="Join raids" hint="Goes along with a raid for its points.">
  <Toggle label="Join raids" checked={m.joinRaids} onchange={(v) => save({ joinRaids: v })} />
</Row>
<Row setting="miner.claimDrops" label="Drops" hint="Twitch wants the game account linked first.">
  <Toggle label="Drops" checked={m.claimDrops} onchange={(v) => save({ claimDrops: v })} />
</Row>

<SectionHead title="More" />
<Row
  setting="miner.watchingEarns"
  label="Watching here earns points"
  hint="Streams you watch in the app count like on twitch.tv, drops included. The miner uses the slots left."
>
  <Toggle label="Watching here earns points" checked={m.watchingEarns} onchange={(v) => save({ watchingEarns: v })} />
</Row>
<Row setting="miner.goals" label="Community goals" hint="Puts points toward a channel’s goals on its own. Spends points.">
  <Toggle label="Community goals" checked={m.goals} onchange={(v) => save({ goals: v })} />
</Row>
<Row setting="miner.chat" label="Sit in their chats" hint="Some channel bots reward people in chat. Each chat counts toward the 100.">
  <Segmented label="Sit in their chats" options={PRESENCE} value={m.chat} onchange={(chat) => save({ chat })} />
</Row>

<SectionHead title="Predictions">Bet your points on Twitch predictions automatically.</SectionHead>
<Row setting="miner.bets.enabled" label="Bet on predictions" hint="Spends points. The first bet accepts Twitch’s prediction terms.">
  <Toggle label="Bet on predictions" checked={b.enabled} onchange={(enabled) => bet({ enabled })} />
</Row>
{#if b.enabled}
  <Row setting="miner.bets.strategy" label="Pick" hint="How the miner chooses a side.">
    <Select label="Pick" width="260px" value={b.strategy} options={STRATEGIES} onchange={(v) => bet({ strategy: v as Strategy })} />
  </Row>
  {#if b.strategy === 'outcome'}
    <Row setting="miner.bets.outcome" label="Side" hint="1 is the first (blue) side.">
      <NumberField label="Side" min={1} max={10} width="90px" value={b.outcome} onchange={(n) => bet({ outcome: n })} />
    </Row>
  {/if}
  {#if b.strategy === 'smart'}
    <Row setting="miner.bets.gap" label="Close is under" hint="Gap between the two sides’ voters, in percent. Close bets go to the better payout.">
      <NumberField label="Close is under" min={0} max={100} width="90px" unit="%" value={b.gap} onchange={(n) => bet({ gap: n })} />
    </Row>
  {/if}
  <Row setting="miner.bets.percent" label="Bet" hint="Percent of your balance.">
    <NumberField label="Bet" min={1} max={100} width="90px" unit="%" value={b.percent} onchange={(n) => bet({ percent: n })} />
  </Row>
  <Row setting="miner.bets.maxPoints" label="At most" hint="Points per bet.">
    <NumberField label="At most" min={10} max={1e9} width="110px" value={b.maxPoints} onchange={(n) => bet({ maxPoints: n })} />
  </Row>
  <Row setting="miner.bets.keep" label="Keep" hint="No bets while the balance is at or under this.">
    <NumberField label="Keep" min={0} max={1e9} width="110px" value={b.keep} onchange={(n) => bet({ keep: n })} />
  </Row>
  <!-- V114-52 A live example, so the three fields above read as one rule. -->
  <p class="example" aria-live="polite">{betExample(b)}</p>
  <Row setting="miner.bets.stealth" label="Stay small" hint="Never bet more than the biggest bet on that side.">
    <Toggle label="Stay small" checked={b.stealth} onchange={(stealth) => bet({ stealth })} />
  </Row>
  <Row setting="miner.bets.delay" label="When" hint="When to place the bet.">
    <span class="pair">
      <NumberField label="Delay" min={0} max={b.delayMode === 'percent' ? 100 : 1800} width="90px" unit={b.delayMode === 'percent' ? '%' : 's'} value={b.delay} onchange={(n) => bet({ delay: n })} />
      <Select label="When" width="220px" value={b.delayMode} options={DELAYS} onchange={(v) => bet({ delayMode: v as DelayMode, delay: v === 'percent' ? Math.min(b.delay, 100) : b.delay })} />
    </span>
  </Row>
  <Row setting="miner.bets.filter" label="Only if" hint="Skips predictions that don’t fit.">
    <span class="pair">
      <Select
        label="Only if"
        width="220px"
        value={b.filter.by}
        options={FILTERS}
        onchange={(v) => bet({ filter: { ...b.filter, by: v as FilterBy } })}
      />
      {#if b.filter.by !== 'none'}
        <Select
          label="Compared"
          width="130px"
          value={b.filter.cmp}
          options={CMPS}
          onchange={(v) => bet({ filter: { ...b.filter, cmp: v as FilterCmp } })}
        />
        <NumberField label="Value" min={-1e9} max={1e9} step={0.01} width="110px" value={b.filter.value} onchange={(n) => bet({ filter: { ...b.filter, value: n } })} />
      {/if}
    </span>
  </Row>
{/if}

<style>
  /* rb-9 A note: the hint size. */
  .note {
    margin: 0 0 6px;
    color: var(--muted);
    font-size: var(--text-hint);
  }
  .rule {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 38px;
    font-size: 0.85rem;
  }
  .rule .hint {
    flex: 1;
    color: var(--dim);
    font-size: var(--text-hint);
  }
  .example {
    margin: 0 0 6px;
    color: var(--muted);
    font-size: var(--text-hint);
    font-variant-numeric: tabular-nums;
  }
  .arrows {
    display: inline-flex;
    flex: none;
  }
  .arrows.gone {
    visibility: hidden;
  }
  /* V108-F59l An off rule keeps its hint at --dim; 70 % opacity took it under 4.5:1. */
  .pair {
    display: inline-flex;
    gap: 6px;
  }
</style>
