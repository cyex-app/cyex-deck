// V115-ST12 The Milestones page's progress lines.

import { formatNumber } from '../../lib/format.ts';
import type { WatchNext } from '../../ipc/stats.ts';
import { formatWatch } from './format.ts';

/** "87h 20m of 100h", "5 of 7 days", "870 of 1.000 messages". */
export function progressText(n: WatchNext): string {
  if (n.unit === 'secs') return `${formatWatch(n.have)} of ${formatWatch(n.need)}`;
  const noun = n.unit === 'days' ? 'days' : 'messages';
  return `${formatNumber(n.have)} of ${formatNumber(n.need)} ${noun}`;
}

/** 0 to 100. */
export function progress(n: WatchNext): number {
  if (!(n.need > 0)) return 0;
  return Math.min(100, Math.max(0, (n.have / n.need) * 100));
}
