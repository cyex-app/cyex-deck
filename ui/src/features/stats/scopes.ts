// V115-ST14 What "Delete" in Settings › Stats removes.

import type { WatchDelete } from '../../ipc/stats.ts';
import { rangeStart } from './format.ts';

export type DeleteScope = 'hour' | 'today' | 'days7' | 'days30' | 'all';

export const DELETE_SCOPES: readonly { value: DeleteScope; label: string }[] = [
  { value: 'hour', label: 'Last hour' },
  { value: 'today', label: 'Today' },
  { value: 'days7', label: 'Last 7 days' },
  { value: 'days30', label: 'Last 30 days' },
  { value: 'all', label: 'Everything' },
];

/** The last hour, or since local midnight of today / 6 / 29 days back (as the ranges count). */
export function deleteRequest(scope: DeleteScope, now: number): WatchDelete {
  if (scope === 'all') return { kind: 'all' };
  if (scope === 'hour') return { kind: 'since', ms: now - 3_600_000 };
  return { kind: 'since', ms: rangeStart(scope, now, null)!.getTime() };
}
