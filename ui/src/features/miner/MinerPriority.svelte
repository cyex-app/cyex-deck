<!-- V116-07 Watch priority on the Miner page, as in the standalone miner: the rules in order,
     locked by default (read only, nothing drags by mistake); unlocked, every rule with a tick
     and a grip (drag, Up/Down on the grip, Alt+Up/Down). Then Fill empty slots and Use my
     follows. It all writes the `miner` settings the engine reads each round. -->
<script lang="ts">
  import { tick } from 'svelte';
  import Button from '../../components/Button.svelte';
  import Checkbox from '../../components/Checkbox.svelte';
  import DragList from '../../components/DragList.svelte';
  import Icon from '../../components/Icon.svelte';
  import IconButton from '../../components/IconButton.svelte';
  import Toggle from '../../components/Toggle.svelte';
  import { hideTip, tooltip } from '../../components/tooltip.svelte';
  import type { MinerRule } from '../../ipc/bindings/MinerRule';
  import { nudge } from '../../lib/order';
  import { settings } from '../../lib/settings.svelte';
  import { readFlag, writeFlag } from './channelSort';
  import {
    EDIT_HINT,
    LOCK_HINT,
    PRIORITY_HINT,
    RULES_OPEN_KEY,
    listIgnored,
    lockedOn,
    reorderRules,
    ruleRows,
    setRuleOn,
    sourceFor,
    usesFollows,
  } from './watchRules';

  const s = $derived(settings.v.miner);
  const rows = $derived(ruleRows(s.order));
  const on = $derived(rows.filter((r) => r.on));
  const off = $derived(rows.filter((r) => !r.on));
  const onIds = $derived(on.map((r) => r.rule.value));
  const info = (v: MinerRule) => rows.find((r) => r.rule.value === v)!.rule;

  let open = $state(readFlag(RULES_OPEN_KEY));
  let box = $state<HTMLElement>();
  let lockBtn = $state<HTMLElement>();

  function setOpen(v: boolean) {
    open = v;
    writeFlag(RULES_OPEN_KEY, v);
  }

  const save = (order: MinerRule[]) => void settings.patch('miner', { order });

  async function move(v: MinerRule, dir: -1 | 1) {
    const moved = nudge(onIds, (x) => x, v, dir);
    if (!moved) return;
    hideTip();
    save(reorderRules(s.order, moved.items));
    await tick();
    box?.querySelector<HTMLElement>(`[data-rule="${v}"] [data-drag-handle]`)?.focus();
    hideTip();
  }

  function gripKey(e: KeyboardEvent, v: MinerRule) {
    if (e.altKey || e.ctrlKey || e.metaKey) return;
    if (e.key !== 'ArrowUp' && e.key !== 'ArrowDown') return;
    e.preventDefault();
    void move(v, e.key === 'ArrowUp' ? -1 : 1);
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key !== 'Escape' || !open) return;
    e.stopPropagation();
    setOpen(false);
    lockBtn?.querySelector('button')?.focus();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section class="panel" aria-labelledby="miner-prio-h" {onkeydown}>
  <header>
    <h2 id="miner-prio-h">Watch priority</h2>
    <span bind:this={lockBtn}>
      <IconButton
        icon={open ? 'lockOpen' : 'lock'}
        label={open ? 'Lock the rules' : 'Change the rules'}
        hint={open ? 'Changes are saved already. Esc locks too.' : 'Unlocks them to tick and drag.'}
        size={14}
        active={!open}
        toggle
        onclick={() => setOpen(!open)}
      />
    </span>
  </header>
  <div class="body" bind:this={box}>
    <p class="hint">{open ? EDIT_HINT : PRIORITY_HINT}</p>
    <p class="hint">A live channel that can earn a badge you want goes before every rule.</p>

    {#if !open}
      {#if on.length}
        <ol class="rules">
          {#each on as { rule: r }, i (r.value)}
            <li class="rule">
              <span class="n">{i + 1}</span>
              <span class="text"><span class="name">{r.label}</span><span class="desc">{r.hint}</span></span>
            </li>
          {/each}
        </ol>
      {:else}
        <p class="empty">No rules on: free slots go by Fill empty slots.</p>
      {/if}
    {:else}
      <DragList key="miner-rules" items={onIds} id={(v) => v} label={(v) => info(v).label} onmove={(next) => save(reorderRules(s.order, next))} handle>
        {#snippet row(v, i)}
          {@const r = info(v)}
          {@const keep = lockedOn(s.order, s.fillSlots, v)}
          <div class="rule edit" data-rule={v}>
            <button
              class="grip"
              type="button"
              data-drag-handle
              aria-label={`Move ${r.label}`}
              use:tooltip={{ label: 'Drag to reorder', hint: 'Or press Up and Down here.' }}
              onkeydown={(e) => gripKey(e, v)}
            >
              <Icon name="grip" size={14} />
            </button>
            <span class="n">{i + 1}</span>
            <span class="text">
              <Checkbox label={r.label} hint={keep ? LOCK_HINT : undefined} disabled={keep} checked onchange={(c) => save(setRuleOn(s.order, v, c))} />
              <span class="desc">{r.hint}</span>
            </span>
          </div>
        {/snippet}
      </DragList>
      {#each off as { rule: r } (r.value)}
        <div class="rule edit off">
          <span class="grip-gap"></span>
          <span class="n"></span>
          <span class="text">
            <Checkbox label={r.label} checked={false} onchange={(c) => save(setRuleOn(s.order, r.value, c))} />
            <span class="desc">{r.hint}</span>
          </span>
        </div>
      {/each}
    {/if}

    <div class="switch-row">
      <span class="text">
        <span class="name">Fill empty slots</span>
        <span class="desc">When the rules leave a slot free, watch the next live channel in the list.</span>
      </span>
      <span class="sw" use:tooltip={{ label: 'Turn a rule on first: otherwise nothing would be watched.', when: () => s.fillSlots && !on.length }}>
        <Toggle label="Fill empty slots" checked={s.fillSlots} disabled={s.fillSlots && !on.length} onchange={(fillSlots) => void settings.patch('miner', { fillSlots })} />
      </span>
    </div>
    <div class="switch-row">
      <span class="text">
        <span class="name">Use my follows</span>
        <span class="desc">Your follows count after your list, minus the ones you skip. Off: only your list.</span>
      </span>
      <Toggle label="Use my follows" checked={usesFollows(s.source)} onchange={(f) => void settings.patch('miner', { source: sourceFor(f) })} />
    </div>
    {#if listIgnored(s.source, s.channels.length)}
      <div class="legacy">
        <span>Only your follows are mined now, not your list.</span>
        <Button small variant="link" onclick={() => void settings.patch('miner', { source: 'listAndFollows' })}>Mine both</Button>
      </div>
    {/if}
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
    padding: 0 4px 0 10px;
    border-bottom: 1px solid var(--border);
  }
  h2 {
    margin: 0;
    overflow: hidden;
    font-size: 0.8rem;
    font-weight: 700;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .body {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px;
  }
  .hint,
  .empty {
    margin: 0;
    color: var(--dim);
    font-size: var(--text-hint);
  }
  .rules {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .rule {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 6px 0;
    border-bottom: 1px solid var(--border);
  }
  .rules .rule:last-child {
    border-bottom: 0;
  }
  .n {
    flex: none;
    width: 16px;
    color: var(--dim);
    font-size: 0.74rem;
    font-weight: 600;
    line-height: 1.6;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .name {
    font-size: 0.85rem;
    font-weight: 600;
  }
  .desc {
    color: var(--dim);
    font-size: var(--text-hint);
  }
  .edit.off .text :global(.cap-text) {
    color: var(--muted);
  }
  /* The checkbox's box sits where the bold name would; the hint lines up under its text. */
  .edit .desc {
    padding-left: 22px;
  }
  .grip,
  .grip-gap {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 20px;
    height: 20px;
  }
  .grip {
    padding: 0;
    background: none;
    border: 0;
    border-radius: var(--r-hair-3);
    color: var(--dim);
    cursor: grab;
  }
  .grip:hover,
  .grip:focus-visible {
    color: var(--text);
  }
  .switch-row {
    display: flex;
    align-items: center;
    gap: 12px;
    padding-top: 8px;
    border-top: 1px solid var(--border);
  }
  .sw {
    display: inline-flex;
  }
  .legacy {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 8px;
    color: var(--muted);
    font-size: var(--text-hint);
  }
</style>
