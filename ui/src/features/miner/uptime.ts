// V114-51 The numbers over the miner's pages: uptime and signed points.

import { formatNumber } from '../../lib/format.ts';

/** "12m", "3h 05m", "2d 4h". Under a minute is "0m". */
export function formatUptime(ms: number): string {
  const mins = Math.max(0, Math.floor(ms / 60_000));
  if (mins < 60) return `${mins}m`;
  const hours = Math.floor(mins / 60);
  if (hours < 24) return `${hours}h ${String(mins % 60).padStart(2, '0')}m`;
  return `${Math.floor(hours / 24)}d ${hours % 24}h`;
}

/** 1250 → "+1.250", -500 → "−500", 0 → "0". */
export function signed(n: number): string {
  return `${n > 0 ? '+' : n < 0 ? '−' : ''}${formatNumber(Math.abs(n))}`;
}

/** `pos` above 0 (green), `neg` below, plain at 0. */
export function tone(n: number): 'pos' | 'neg' | '' {
  return n > 0 ? 'pos' : n < 0 ? 'neg' : '';
}
