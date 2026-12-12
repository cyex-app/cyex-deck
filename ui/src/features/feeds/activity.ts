// V114-37 The Activity feed: what each kind is called, which kinds show (kept per browser like
// the reward pins), and the dot colour a row takes from the shared feed list.

import type { Chip } from '../../components/FilterChips.svelte';
import type { ActivityKind } from '../../ipc/bindings/ActivityKind';

export const FILTER_KEY = 'cyex.activityOff';

export const ACTIVITY_KINDS: { kind: ActivityKind; label: string }[] = [
  { kind: 'sub', label: 'Subs' },
  { kind: 'resub', label: 'Resubs' },
  { kind: 'gift', label: 'Gifts' },
  { kind: 'bits', label: 'Bits' },
  { kind: 'raid', label: 'Raids' },
  { kind: 'redemption', label: 'Redemptions' },
  { kind: 'streak', label: 'Streaks' },
  { kind: 'announcement', label: 'Announcements' },
];

type Store = Pick<Storage, 'getItem' | 'setItem'>;

function disk(): Store | null {
  try {
    return typeof localStorage === 'undefined' ? null : localStorage;
  } catch {
    return null;
  }
}

/** The kinds switched off. Nothing stored: all show. */
export function offKinds(store: Store | null = disk()): Set<ActivityKind> {
  try {
    const v: unknown = JSON.parse(store?.getItem(FILTER_KEY) ?? '[]');
    const known = new Set(ACTIVITY_KINDS.map((k) => k.kind));
    return new Set(Array.isArray(v) ? v.filter((k): k is ActivityKind => known.has(k)) : []);
  } catch {
    return new Set();
  }
}

export function saveOffKinds(off: ReadonlySet<ActivityKind>, store: Store | null = disk()): void {
  try {
    store?.setItem(FILTER_KEY, JSON.stringify([...off]));
  } catch {
    // Full or blocked storage: the filter just doesn't last.
  }
}

/** The chips for the header: on unless the kind is off. */
export function chipsFor(off: ReadonlySet<ActivityKind>): Chip[] {
  return ACTIVITY_KINDS.map((k) => ({ key: k.kind, label: k.label, on: !off.has(k.kind) }));
}

/** `off` with `kind` flipped. */
export function flip(off: ReadonlySet<ActivityKind>, kind: ActivityKind): Set<ActivityKind> {
  const next = new Set(off);
  if (!next.delete(kind)) next.add(kind);
  return next;
}

/** The class the shared feed list colours its dot by. */
export function dotKind(kind: ActivityKind): string {
  switch (kind) {
    case 'sub':
    case 'resub':
      return 'sub';
    case 'bits':
      return 'cheer';
    case 'streak':
      return 'follow';
    default:
      return kind;
  }
}
