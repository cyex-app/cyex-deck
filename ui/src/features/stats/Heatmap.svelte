<!-- V115-ST6 When you watch (V115-ST25 and when you chat): 7 rows (Monday first) × 24 local hours in five steps of the accent
     (grey in the Mono themes). One tab stop; arrow keys move between cells and the tooltip
     follows focus. One tooltip for the grid (no listener per cell). -->
<script lang="ts">
  import { hideTip, showTip } from '../../components/tooltip.svelte';
  import { hourLabel, WEEKDAYS } from './format';
  import { CELLS, cellTip, COLS, firstCell, heatSteps, moveCell } from './heat';
  import { S } from './strings';

  interface Props {
    /** 168 values (seconds unless `tip` says otherwise), Monday 00:00 first. */
    values: readonly number[];
    loading?: boolean;
    /** V115-ST25 The grid's name and a cell's text: "When you chat", "… · 14 messages". */
    label?: string;
    tip?: (i: number, value: number) => string;
  }

  let { values, loading = false, label = S.heatmap, tip = cellTip }: Props = $props();

  const uid = $props.id();
  const steps = $derived(loading ? Array<number>(CELLS).fill(0) : heatSteps(values));
  let active = $state(-1);
  let grid = $state<HTMLElement>();

  const cellEl = (i: number) => grid?.querySelector<HTMLElement>(`[data-i="${i}"]`) ?? null;

  function tipFor(i: number) {
    const el = cellEl(i);
    if (el) showTip(el, { label: tip(i, values[i] ?? 0) });
  }

  function onfocus() {
    if (active < 0) active = firstCell(values);
    tipFor(active);
  }

  function onkeydown(e: KeyboardEvent) {
    const next = moveCell(Math.max(0, active), e.key, e.ctrlKey);
    if (next === null) return;
    e.preventDefault();
    active = next;
    tipFor(next);
  }

  function onmove(e: MouseEvent) {
    const cell = (e.target as HTMLElement).closest<HTMLElement>('[data-i]');
    if (!cell) return;
    const i = Number(cell.dataset.i);
    showTip(cell, { label: tip(i, values[i] ?? 0) });
  }

  const HOURS = [0, 6, 12, 18];
  /** V115-ST19 An hour label starts exactly over its column: 24 columns, 23 gaps of 3 px. */
  const hourLeft = (h: number) => `calc((100% - ${(COLS - 1) * 3}px) * ${h / COLS} + ${h * 3}px)`;
</script>

<div class="heat">
  <div class="days" aria-hidden="true">
    {#each WEEKDAYS as d (d)}<span>{d.slice(0, 3)}</span>{/each}
  </div>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex (one tab stop for the whole grid, the cells follow with arrow keys) -->
  <div
    class="grid"
    role="grid"
    tabindex="0"
    aria-label={label}
    aria-activedescendant={active >= 0 ? `${uid}-${active}` : undefined}
    bind:this={grid}
    {onfocus}
    onblur={hideTip}
    {onkeydown}
    onmousemove={onmove}
    onmouseleave={hideTip}
  >
    {#each WEEKDAYS as day, r (day)}
      <div class="row" role="row">
        {#each { length: COLS } as _, c (c)}
          {@const i = r * COLS + c}
          <span
            id="{uid}-{i}"
            class="cell s{steps[i]}"
            class:on={i === active}
            data-i={i}
            role="gridcell"
            aria-label={tip(i, values[i] ?? 0)}
          ></span>
        {/each}
      </div>
    {/each}
  </div>
  <div class="hours" aria-hidden="true">
    {#each HOURS as h (h)}<span style:left={hourLeft(h)}>{hourLabel(h)}</span>{/each}
  </div>
  <div class="legend" aria-hidden="true">
    <span>{S.less}</span>
    {#each [0, 1, 2, 3, 4] as s (s)}<span class="cell s{s}"></span>{/each}
    <span>{S.more}</span>
  </div>
</div>

<style>
  .heat {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    gap: 6px 8px;
  }
  .days {
    display: grid;
    grid-template-rows: repeat(7, 1fr);
    gap: 3px;
    color: var(--dim);
    font-size: 0.7rem;
  }
  .days span {
    display: flex;
    align-items: center;
    line-height: 1;
  }
  .grid {
    display: grid;
    grid-template-rows: repeat(7, 1fr);
    gap: 3px;
    border-radius: var(--r-surface);
  }
  .grid:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: 3px;
  }
  .row {
    display: grid;
    grid-template-columns: repeat(24, minmax(0, 1fr));
    gap: 3px;
  }
  /* V115-ST26 The grid fills the column: cells are square up to 28 px tall, then only widen,
     so the legend ends on the column's right edge at any width. */
  .cell {
    display: block;
    aspect-ratio: 1;
    min-height: 10px;
    max-height: 28px;
    border-radius: var(--r-hair-2);
  }
  .grid .cell.on {
    box-shadow: 0 0 0 2px var(--focus-ring);
  }
  .grid:not(:focus-visible) .cell.on {
    box-shadow: none;
  }
  /* Five steps of the readable accent on the surface; Mono themes make it grey. */
  .s0 {
    background: var(--neutral-chip);
  }
  .s1 {
    background: color-mix(in srgb, var(--accent-line) 28%, var(--surface));
  }
  .s2 {
    background: color-mix(in srgb, var(--accent-line) 50%, var(--surface));
  }
  .s3 {
    background: color-mix(in srgb, var(--accent-line) 74%, var(--surface));
  }
  .s4 {
    background: var(--accent-line);
  }
  .hours {
    grid-column: 2;
    position: relative;
    height: 1.2em;
    color: var(--dim);
    font-size: 0.7rem;
    font-variant-numeric: tabular-nums;
  }
  .hours span {
    position: absolute;
    top: 0;
  }
  .legend {
    grid-column: 2;
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 3px;
    color: var(--dim);
    font-size: 0.7rem;
  }
  .legend .cell {
    width: 11px;
    min-height: 11px;
  }
  .legend span:first-child {
    margin-right: 4px;
  }
  .legend span:last-child {
    margin-left: 4px;
  }
</style>
