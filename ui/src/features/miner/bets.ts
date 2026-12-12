// V114-52 The Bets page: the summary line, the state chips and the show-more cut.

import type { RecentBet } from '../../ipc/bindings/RecentBet';
import { formatNumber } from '../../lib/format.ts';
import { signed } from './uptime.ts';

export const PAGE = 10;

/** "7 bets this session · 4 won · 2 lost · 1 open · net +1.250", parts at 0 left out. */
export function summary(bets: readonly RecentBet[]): string {
  if (!bets.length) return '';
  const count = (s: RecentBet['state']) => bets.filter((b) => b.state === s).length;
  const net = bets.reduce((sum, b) => sum + (b.resultPoints ?? 0), 0);
  const parts = [`${formatNumber(bets.length)} ${bets.length === 1 ? 'bet' : 'bets'} this session`];
  for (const [n, word] of [
    [count('won'), 'won'],
    [count('lost'), 'lost'],
    [count('open'), 'open'],
    [count('refunded'), 'refunded'],
  ] as const) {
    if (n) parts.push(`${formatNumber(n)} ${word}`);
  }
  if (net) parts.push(`net ${signed(net)}`);
  return parts.join(' · ');
}

export interface Chip {
  text: string;
  tone: 'pos' | 'neg' | '';
}

/** Open, Won +N, Lost −N, Refunded. */
export function chip(b: RecentBet): Chip {
  const n = b.resultPoints;
  switch (b.state) {
    case 'won':
      return { text: n ? `Won +${formatNumber(Math.abs(n))}` : 'Won', tone: 'pos' };
    case 'lost':
      return { text: n ? `Lost −${formatNumber(Math.abs(n))}` : 'Lost', tone: 'neg' };
    case 'refunded':
      return { text: 'Refunded', tone: '' };
    default:
      return { text: 'Open', tone: '' };
  }
}

/** The first `shown` bets (they come newest first). */
export function cut<T>(list: readonly T[], shown: number): T[] {
  return list.slice(0, Math.max(0, shown));
}
