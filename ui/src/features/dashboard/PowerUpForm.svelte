<!-- V114-22 A Custom Power-up's fields, for a new one or a change: name, Bits price,
     description, colour, whether the viewer types a message, and the limits and cooldown.
     The first thing Twitch would refuse shows under the fields; Rust checks the same before it sends. -->
<script lang="ts">
  import Button from '../../components/Button.svelte';
  import Checkbox from '../../components/Checkbox.svelte';
  import NumberField from '../../components/NumberField.svelte';
  import type { DashPowerUpEdit } from '../../ipc/bindings/DashPowerUpEdit';
  import { formatSecs, parseDuration } from '../../lib/format';
  import { focusIn, onEscape } from '../streammanager/onEscape';
  import { BITS_MAX, BITS_MIN, COLORS, problem, PROMPT_MAX, sameEdit, TITLE_MAX } from './powerUps';

  interface Props {
    start: DashPowerUpEdit;
    editing: boolean;
    busy: boolean;
    onsave: (edit: DashPowerUpEdit) => void;
    oncancel: () => void;
  }

  let { start, editing, busy, onsave, oncancel }: Props = $props();

  // A copy to edit; `start` stays as it was.
  // svelte-ignore state_referenced_locally
  let e = $state<DashPowerUpEdit>({ ...start });
  // svelte-ignore state_referenced_locally
  let cooldownText = $state(start.cooldownSeconds ? formatSecs(start.cooldownSeconds) : '5m');
  /** Text in the price box that isn't a number. */
  let bitsBad = $state(false);
  let seen = $state(false);

  const cooldownOk = $derived(e.cooldownSeconds === null || parseDuration(cooldownText) !== null);
  const wrong = $derived(bitsBad ? `Bits: ${BITS_MIN} to 10.000.` : !cooldownOk ? 'Cooldowns look like 30s, 5m or 1h.' : problem(e));
  const changed = $derived(!editing || !sameEdit(e, start));

  function setCooldown(text: string) {
    cooldownText = text;
    const s = parseDuration(text);
    if (e.cooldownSeconds !== null && s !== null) e.cooldownSeconds = s;
  }

  function limit(key: 'maxPerStream' | 'maxPerUser', on: boolean) {
    e[key] = on ? 10 : null;
  }

  function submit() {
    seen = true;
    if (wrong || busy || !changed) return;
    onsave({ ...e, title: e.title.trim(), prompt: e.prompt.trim() });
  }
</script>

<form
  class="form"
  use:onEscape={oncancel}
  onsubmit={(ev) => {
    ev.preventDefault();
    submit();
  }}
>
  <div class="line">
    <input class="field grow" placeholder="Name" aria-label="Name" maxlength={TITLE_MAX} bind:value={e.title} onblur={() => (seen = true)} use:focusIn />
    <NumberField label="Price in Bits" min={BITS_MIN} max={BITS_MAX} width="110px" unit="bits" value={e.bits} onchange={(n) => (e.bits = n)} oninvalid={(b) => (bitsBad = b)} />
  </div>
  <textarea class="field area" placeholder="Description (optional)" aria-label="Description" maxlength={PROMPT_MAX} rows="2" bind:value={e.prompt}></textarea>
  <div class="colors" role="radiogroup" aria-label="Color">
    {#each COLORS as c (c)}
      <button type="button" class="swatch" class:on={e.color.toLowerCase() === c.toLowerCase()} style:background={c} role="radio" aria-checked={e.color.toLowerCase() === c.toLowerCase()} aria-label="Color {c}" onclick={() => (e.color = c)}></button>
    {/each}
    <label class="pick" aria-label="Other color">
      <input type="color" value={(e.color || '#145aff').toLowerCase()} oninput={(ev) => (e.color = ev.currentTarget.value.toUpperCase())} />
    </label>
  </div>
  <div class="opts">
    <div class="line"><Checkbox label="Viewer types a message" checked={e.inputRequired} onchange={(on) => (e.inputRequired = on)} /></div>
    <div class="line">
      <Checkbox label="Cooldown" checked={e.cooldownSeconds !== null} onchange={(on) => (e.cooldownSeconds = on ? (parseDuration(cooldownText) ?? 300) : null)} />
      {#if e.cooldownSeconds !== null}
        <input class="field short" class:bad={!cooldownOk} placeholder="5m" aria-label="Cooldown, like 30s, 5m or 1h" value={cooldownText} oninput={(ev) => setCooldown(ev.currentTarget.value)} />
      {/if}
    </div>
    <div class="line">
      <Checkbox label="Limit per stream" checked={e.maxPerStream !== null} onchange={(on) => limit('maxPerStream', on)} />
      {#if e.maxPerStream !== null}
        <NumberField label="Per stream" min={1} max={1000000} width="90px" value={e.maxPerStream} onchange={(n) => (e.maxPerStream = n)} />
      {/if}
    </div>
    <div class="line">
      <Checkbox label="Limit per viewer" checked={e.maxPerUser !== null} onchange={(on) => limit('maxPerUser', on)} />
      {#if e.maxPerUser !== null}
        <NumberField label="Per viewer per stream" min={1} max={1000000} width="90px" value={e.maxPerUser} onchange={(n) => (e.maxPerUser = n)} />
      {/if}
    </div>
  </div>
  {#if seen && wrong}<p class="note bad">{wrong}</p>{/if}
  <div class="line">
    <Button small variant="primary" type="submit" disabled={busy || !changed || (seen && wrong !== null)}>{editing ? 'Save' : 'Create'}</Button>
    <Button small variant="ghost" onclick={oncancel}>Cancel</Button>
  </div>
</form>

<style>
  .form {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--r-surface);
  }
  .form :global(.field) {
    background: var(--surface);
  }
  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    min-height: 28px;
  }
  .grow {
    flex: 1 1 140px;
  }
  .area {
    height: auto;
    padding: 6px 10px;
    resize: vertical;
    font: inherit;
    font-size: 0.85rem;
  }
  .short {
    width: 80px;
  }
  .bad {
    border-color: var(--red);
  }
  p.bad {
    margin: 0;
    color: var(--red);
    font-size: 0.78rem;
  }
  .colors {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .swatch,
  .pick {
    width: 20px;
    height: 20px;
    padding: 0;
    border: 1px solid var(--border-strong);
    border-radius: var(--r-inner-3);
    cursor: pointer;
  }
  .swatch.on {
    outline: 2px solid var(--text);
    outline-offset: 1px;
  }
  .pick {
    position: relative;
    overflow: hidden;
    background: conic-gradient(#fa2828, #ffca5f, #00c7ac, #145aff, #9147ff, #fa2828);
  }
  .pick input {
    position: absolute;
    inset: 0;
    opacity: 0;
    cursor: pointer;
  }
  .opts {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
</style>
