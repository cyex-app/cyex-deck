// V114-50 The channel table's view-only sorting, the "show all" cut and the cell texts.

import type { KindTotal } from '../../ipc/bindings/KindTotal';
import type { MinedChannel } from '../../ipc/bindings/MinedChannel';
import { formatNumber } from '../../lib/format.ts';
import { KIND_LABELS } from './kindLabels.ts';

export type SortKey = 'points' | 'session' | 'watched' | 'streak';
export interface SortState {
  key: SortKey;
  /** `desc`: highest first. */
  dir: 'desc' | 'asc';
}

/** How many rows show before "Show all". */
export const SHOWN = 20;

const KEYS: readonly SortKey[] = ['points', 'session', 'watched', 'streak'];

/** A column's click: a new column starts highest first, the same one flips. */
export function nextSort(cur: SortState | null, key: SortKey): SortState {
  if (cur?.key === key) return { key, dir: cur.dir === 'desc' ? 'asc' : 'desc' };
  return { key, dir: 'desc' };
}

/** The number a column sorts by; null when not known (sorted last). */
export function sortValue(info: MinedChannel | undefined, key: SortKey): number | null {
  if (!info) return null;
  switch (key) {
    case 'points':
      return info.balance;
    case 'session':
      return info.sessionGain;
    case 'watched':
      return info.sessionMinutes;
    case 'streak':
      return info.streakCount;
  }
}

/** `rows` sorted by the state, stable, unknown values last whichever way it goes. With no
 *  state the list's own order. */
export function sortRows<T>(rows: readonly T[], value: (row: T, key: SortKey) => number | null, state: SortState | null): T[] {
  if (!state) return [...rows];
  const sign = state.dir === 'desc' ? -1 : 1;
  return rows
    .map((row, i) => ({ row, i, v: value(row, state.key) }))
    .sort((a, b) => {
      if (a.v === null || b.v === null) return a.v === b.v ? a.i - b.i : a.v === null ? 1 : -1;
      return a.v === b.v ? a.i - b.i : (a.v - b.v) * sign;
    })
    .map((x) => x.row);
}

/** The rows to draw: all, or the first `SHOWN` unless `all`. `hidden` is how many are cut. */
export function cut<T>(rows: readonly T[], all: boolean, limit = SHOWN): { shown: T[]; hidden: number } {
  if (all || rows.length <= limit) return { shown: [...rows], hidden: 0 };
  return { shown: rows.slice(0, limit), hidden: rows.length - limit };
}

/** 12 → "12m", 65 → "1h 05m". */
export function formatMinutes(m: number): string {
  const n = Math.max(0, Math.floor(m));
  return n >= 60 ? `${Math.floor(n / 60)}h ${String(n % 60).padStart(2, '0')}m` : `${n}m`;
}

const signed = (n: number) => `${n > 0 ? '+' : n < 0 ? '−' : ''}${formatNumber(Math.abs(n))}`;

/** A session gain: "+1.234", "−50", "0", or a dash when unknown. */
export function formatGain(n: number | null): string {
  return n === null ? '–' : signed(n);
}

/** A streak count or a dash. */
export function formatStreak(n: number | null): string {
  return n === null ? '–' : formatNumber(n);
}

/** The earn history, one line per reason: "Watching ×12 (+120)". Empty when nothing yet. */
export function earnLines(earned: readonly KindTotal[]): string[] {
  return earned.map((k) => `${KIND_LABELS[k.kind] ?? KIND_LABELS.other} ×${formatNumber(k.count)} (${signed(k.points)})`);
}

export interface SubPart {
  kind: 'stream' | 'game' | 'title' | 'viewers';
  text: string;
}

/** The line under a live channel's name, parts that are not known left out; null offline. */
export function subParts(info: MinedChannel | undefined): SubPart[] | null {
  if (!info?.live) return null;
  const out: SubPart[] = [];
  if (info.streamMinutes != null) out.push({ kind: 'stream', text: `${formatMinutes(info.streamMinutes)} this stream` });
  if (info.game) out.push({ kind: 'game', text: info.game });
  if (info.title) out.push({ kind: 'title', text: info.title });
  if (info.viewers != null) out.push({ kind: 'viewers', text: `${formatNumber(info.viewers)} ${info.viewers === 1 ? 'viewer' : 'viewers'}` });
  return out;
}

// What the table remembers between visits.
export const SORT_KEY = 'cyex.minerSort';
export const ALL_KEY = 'cyex.minerShowAll';
export const LOCK_KEY = 'cyex.minerOrderLocked';

export function parseSort(raw: string | null): SortState | null {
  if (!raw) return null;
  try {
    const v = JSON.parse(raw) as Partial<SortState> | null;
    if (v && KEYS.includes(v.key as SortKey) && (v.dir === 'desc' || v.dir === 'asc')) return { key: v.key as SortKey, dir: v.dir };
  } catch {
    // Not ours: list order.
  }
  return null;
}

export function readFlag(key: string): boolean {
  try {
    return localStorage.getItem(key) === '1';
  } catch {
    return false;
  }
}

export function writeFlag(key: string, on: boolean): void {
  try {
    localStorage.setItem(key, on ? '1' : '0');
  } catch {
    // Not kept this time.
  }
}

export function readSort(): SortState | null {
  try {
    return parseSort(localStorage.getItem(SORT_KEY));
  } catch {
    return null;
  }
}

export function writeSort(s: SortState | null): void {
  try {
    if (s) localStorage.setItem(SORT_KEY, JSON.stringify(s));
    else localStorage.removeItem(SORT_KEY);
  } catch {
    // Not kept this time.
  }
}

/** V116-07 The channel area's tab: your list or your follows. View only; mining follows is a setting. */
export type MinerTab = 'list' | 'follows';
export const VIEW_KEY = 'cyex.minerTab';

export function parseView(raw: string | null, fallback: MinerTab): MinerTab {
  return raw === 'list' || raw === 'follows' ? raw : fallback;
}

export function readView(key: string, fallback: MinerTab): MinerTab {
  try {
    return parseView(localStorage.getItem(key), fallback);
  } catch {
    return fallback;
  }
}

export function writeView(key: string, tab: MinerTab): void {
  try {
    localStorage.setItem(key, tab);
  } catch {
    // Not kept this time.
  }
}
