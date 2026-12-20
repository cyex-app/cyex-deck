<!-- V116-07 Predictions on the Miner page, as in the standalone miner: on or off, which side,
     how much. The same `miner.bets` settings as Settings › Miner, which keeps the rest (when,
     filters, stay small); the Bets tab lists what was bet. -->
<script lang="ts">
  import Button from '../../components/Button.svelte';
  import NumberField from '../../components/NumberField.svelte';
  import Select from '../../components/Select.svelte';
  import Toggle from '../../components/Toggle.svelte';
  import type { Bets } from '../../ipc/bindings/Bets';
  import type { Strategy } from '../../ipc/bindings/Strategy';
  import { settings } from '../../lib/settings.svelte';
  import { betExample } from './betExample';
  import { STRATEGIES } from './betOptions';

  interface Props {
    /** Opens Settings › Miner. */
    onsettings: () => void;
    /** Shows the Bets tab. */
    onbets: () => void;
  }

  let { onsettings, onbets }: Props = $props();

  const b = $derived(settings.v.miner.bets);
  const bet = (patch: Partial<Bets>) => void settings.patch('miner', { bets: { ...b, ...patch } });
</script>

<section class="panel" aria-labelledby="miner-bets-h">
  <header>
    <h2 id="miner-bets-h">Predictions</h2>
    <Toggle label="Bet on predictions" checked={b.enabled} onchange={(enabled) => bet({ enabled })} />
  </header>
  <div class="body">
    <p class="hint">Bets channel points on predictions in your channels. You can lose points. The first bet accepts Twitch’s prediction terms.</p>
    {#if b.enabled}
      <span class="field">
        <span class="name">Bet on</span>
        <Select label="Bet on" width="100%" value={b.strategy} options={STRATEGIES} onchange={(v) => bet({ strategy: v as Strategy })} />
      </span>
      <div class="pair">
        <span class="field">
          <span class="name">Share of your points</span>
          <NumberField label="Share of your points" min={1} max={100} width="90px" unit="%" value={b.percent} onchange={(n) => bet({ percent: n })} />
        </span>
        <span class="field">
          <span class="name">Most per bet</span>
          <NumberField label="Most per bet" min={10} max={1e9} width="110px" value={b.maxPoints} onchange={(n) => bet({ maxPoints: n })} />
        </span>
      </div>
      <p class="hint" aria-live="polite">{betExample(b)}</p>
    {/if}
    <div class="links">
      <Button small variant="link" onclick={onbets}>Recent bets</Button>
      <Button small variant="link" onclick={onsettings}>More bet settings</Button>
    </div>
  </div>
</section>

<style>
  .panel {
    container-type: inline-size;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--r-surface);
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    height: 34px;
    padding: 0 10px;
    border-bottom: 1px solid var(--border);
  }
  h2 {
    margin: 0;
    font-size: 0.8rem;
    font-weight: 700;
  }
  .body {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 10px;
  }
  .hint {
    margin: 0;
    color: var(--dim);
    font-size: var(--text-hint);
    font-variant-numeric: tabular-nums;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .name {
    color: var(--muted);
    font-size: 0.8rem;
    font-weight: 600;
  }
  .pair {
    display: flex;
    flex-wrap: wrap;
    gap: 10px 16px;
  }
  .links {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 16px;
  }
</style>
