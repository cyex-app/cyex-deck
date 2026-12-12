// V114-52 The example line under the bet size fields: what the miner would bet with 10.000
// points on a channel. Mirrors crates/miner/src/bet.rs `amount` (stealth is left out).

import { formatNumber } from '../../lib/format.ts';

/** Twitch's smallest bet. */
export const MIN_BET = 10;
export const EXAMPLE_BALANCE = 10_000;

/** Points bet for `balance`; 0 means no bet. Same rule as Rust: keep, percent, cap, minimum. */
export function betAmount(o: { percent: number; maxPoints: number; keep: number }, balance: number): number {
  if (balance <= o.keep) return 0;
  const a = Math.min(Math.floor((balance * o.percent) / 100), o.maxPoints);
  return a < MIN_BET ? 0 : a;
}

/** The line shown under the fields. */
export function betExample(o: { percent: number; maxPoints: number; keep: number }, balance = EXAMPLE_BALANCE): string {
  const n = formatNumber(balance);
  if (balance <= o.keep) return `With ${n} points it keeps them all.`;
  const a = betAmount(o, balance);
  if (!a) return 'Under Twitch’s 10 point minimum, so it skips the bet.';
  return `With ${n} points on a channel, it bets ${formatNumber(a)}.`;
}
