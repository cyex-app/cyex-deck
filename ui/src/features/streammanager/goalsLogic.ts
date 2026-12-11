// V114-18 The Goals panel: names, progress and the sign-in line. Pure parts.

import { formatNumber } from '../../lib/format.ts';

/** What Twitch calls a goal, in the words the activity feed uses. */
export function goalName(kind: string): string {
  switch (kind) {
    case 'follower':
      return 'Follower goal';
    case 'subscription':
    case 'subscription_count':
      return 'Sub goal';
    case 'new_subscription':
    case 'new_subscription_count':
      return 'New sub goal';
    case 'new_bit':
      return 'Bits goal';
    case 'new_cheerer':
      return 'Cheerer goal';
    default:
      return 'Goal';
  }
}

/** Whole percent done, kept between 0 and 100; 0 when there is no target. */
export function percent(current: number, target: number): number {
  if (!(target > 0) || !(current > 0)) return 0;
  return Math.min(100, Math.floor((current * 100) / target));
}

/** Seconds a hype train has left, never below 0; null when the time isn't known. */
export function hypeLeft(expiresAt: string, now = Date.now()): number | null {
  const t = Date.parse(expiresAt);
  if (!expiresAt || Number.isNaN(t)) return null;
  return Math.max(0, Math.round((t - now) / 1000));
}

/** `1.234 USD`: whole units only, dotted thousands. */
export function money(units: number, currency: string): string {
  return `${formatNumber(Math.round(units))}${currency ? ` ${currency}` : ''}`;
}

const NAMES: Record<string, string> = { goals: 'Goals', hype: 'The hype train', charity: 'Charity' };

/** One short line for the parts the sign-in can't read yet; empty when none is missing. */
export function missingText(missing: readonly string[]): string {
  const names = missing.map((m) => NAMES[m]).filter(Boolean);
  if (!names.length) return '';
  const low = names.map((n, i) => (i ? n.toLowerCase() : n));
  const list = low.length === 1 ? low[0] : `${low.slice(0, -1).join(', ')} and ${low[low.length - 1]}`;
  return `${list} ${names.length > 1 || names[0] === 'Goals' ? 'need' : 'needs'} it.`;
}
