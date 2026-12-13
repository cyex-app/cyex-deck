// V115-ST6 The week × hour heatmap: 7 rows (Monday first) × 24 local hours, five steps.

import { dayLabel, formatWatch, hourLabel, plural, WEEKDAYS } from './format.ts';

export const ROWS = 7;
export const COLS = 24;
export const CELLS = ROWS * COLS;

/** Step 0 (nothing) to 4 for each value: the non-zero values split into quartiles, so a
 *  few big evenings don't leave every other cell at the lightest step. */
export function heatSteps(values: readonly number[]): number[] {
  const cells = Array.from({ length: CELLS }, (_, i) => Math.max(0, values[i] ?? 0));
  const lit = cells.filter((v) => v > 0).sort((a, b) => a - b);
  if (!lit.length) return cells.map(() => 0);
  const cut = (q: number) => lit[Math.max(0, Math.ceil(q * lit.length) - 1)];
  const [c1, c2, c3, top] = [cut(0.25), cut(0.5), cut(0.75), lit[lit.length - 1]];
  // The busiest cells are always the top step, even when all lit cells are alike.
  return cells.map((v) => (v <= 0 ? 0 : v >= top ? 4 : v <= c1 ? 1 : v <= c2 ? 2 : v <= c3 ? 3 : 4));
}

/** "Tuesday 21:00 to 22:00" for cell `i`. */
function cellWhen(i: number): string {
  const row = Math.floor(i / COLS);
  const hour = i % COLS;
  return `${WEEKDAYS[row]} ${hourLabel(hour)} to ${hourLabel(hour + 1)}`;
}

/** "Tuesday 21:00 to 22:00 · 3h 20m" for cell `i`. */
export function cellTip(i: number, secs: number): string {
  return `${cellWhen(i)} · ${formatWatch(secs)}`;
}

/** V115-ST25 "Saturday 22:00 to 23:00 · 14 messages" for cell `i`. */
export function chatCellTip(i: number, messages: number): string {
  return `${cellWhen(i)} · ${plural(messages, 'message')}`;
}

/** V115-ST25 The dim line under "When you chat": messages from before hours were kept can't be
 *  placed. Null when the grid shows every message in the range. */
export function chatHeatNote(c: { messages: number; unplaced: number; hoursFrom: string | null }): string | null {
  if (c.messages <= 0) return 'No messages in this range.';
  if (c.unplaced <= 0) return null;
  return c.hoursFrom ? `Shows messages since ${dayLabel(c.hoursFrom)}.` : 'Messages you send from now on show up here.';
}

/** Arrow keys, Home/End (row) and Ctrl+Home/End (grid): the next cell, or null for other keys. */
export function moveCell(i: number, key: string, ctrl = false): number | null {
  const row = Math.floor(i / COLS);
  const col = i % COLS;
  switch (key) {
    case 'ArrowLeft':
      return col > 0 ? i - 1 : i;
    case 'ArrowRight':
      return col < COLS - 1 ? i + 1 : i;
    case 'ArrowUp':
      return row > 0 ? i - COLS : i;
    case 'ArrowDown':
      return row < ROWS - 1 ? i + COLS : i;
    case 'Home':
      return ctrl ? 0 : row * COLS;
    case 'End':
      return ctrl ? CELLS - 1 : row * COLS + COLS - 1;
    default:
      return null;
  }
}

/** The cell to start on when the grid takes focus: the busiest, else Monday 00:00. */
export function firstCell(values: readonly number[]): number {
  let best = 0;
  for (let i = 1; i < CELLS; i++) if ((values[i] ?? 0) > (values[best] ?? 0)) best = i;
  return best;
}
