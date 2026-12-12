// V114-47 The watch rules in Settings: names, hints, the list as shown, and when the last
// ticked rule may be unticked. Data from settings may hold a rule this build doesn't know.

import type { MinerRule } from '../../ipc/bindings/MinerRule';

export interface RuleInfo {
  value: MinerRule;
  label: string;
  hint: string;
}

export const RULES: RuleInfo[] = [
  { value: 'starred', label: 'Starred channels', hint: 'The channels you starred, in list order.' },
  { value: 'streak', label: 'Watch streaks', hint: 'Streams where the streak isn’t earned yet.' },
  { value: 'longestStreak', label: 'Longest watch streak', hint: 'Channels with the longest streak to keep.' },
  { value: 'drops', label: 'Drops', hint: 'Channels with drops running.' },
  { value: 'multiplier', label: 'Point multipliers', hint: 'Channels where you earn more, e.g. as a sub.' },
  { value: 'fewestPoints', label: 'Fewest points', hint: 'Catch up where you have little.' },
  { value: 'mostPoints', label: 'Most points', hint: 'Keep growing the biggest balance.' },
  { value: 'listOrder', label: 'List order', hint: 'From the top of your list.' },
];

/** Ticked rules in their order (unknown ones dropped), then the unticked ones. */
export function ruleRows(order: readonly string[]): { rule: RuleInfo; on: boolean }[] {
  const seen = new Set<string>();
  const on: { rule: RuleInfo; on: boolean }[] = [];
  for (const v of order) {
    const rule = RULES.find((r) => r.value === v);
    if (!rule || seen.has(v)) continue;
    seen.add(v);
    on.push({ rule, on: true });
  }
  return [...on, ...RULES.filter((r) => !seen.has(r.value)).map((rule) => ({ rule, on: false }))];
}

/** Without Fill empty slots, at least one rule stays ticked: else nothing is ever watched. */
export function lockedOn(order: readonly string[], fill: boolean, value: MinerRule): boolean {
  if (fill) return false;
  const known = ruleRows(order).filter((r) => r.on);
  return known.length <= 1 && known[0]?.rule.value === value;
}

export const LOCK_HINT = 'Keep one rule on, or turn on Fill empty slots: otherwise nothing would be watched.';
