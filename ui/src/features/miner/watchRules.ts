// V114-47 The watch rules in Settings: names, hints, the list as shown, and when the last
// ticked rule may be unticked. Data from settings may hold a rule this build doesn't know.

import type { MineSource } from '../../ipc/bindings/MineSource';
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

// V116-07 The Watch priority panel on the Miner page.

/** The standalone miner's line over its rules. */
export const PRIORITY_HINT =
  'Twitch counts 2 streams at a time. Rules are tried from the top until both slots are taken; channels higher in the list win ties.';
/** Over the rules while they can be changed. */
export const EDIT_HINT = 'Tick the rules you want and drag them into order. Changes are saved as you make them.';
/** Rules unlocked on the Miner page (view-only, per window). Locked is the default. */
export const RULES_OPEN_KEY = 'cyex.minerRulesOpen';

/** The order with `rule` ticked (added at the end) or unticked. Unknown rules stay as they are. */
export function setRuleOn(order: readonly MinerRule[], rule: MinerRule, on: boolean): MinerRule[] {
  if (!on) return order.filter((r) => r !== rule);
  return order.includes(rule) ? [...order] : [...order, rule];
}

/** The ticked rules dragged into `next`; rules the panel doesn't show (unknown) keep their place after. */
export function reorderRules(order: readonly MinerRule[], next: readonly MinerRule[]): MinerRule[] {
  const shown = new Set(next);
  return [...next, ...order.filter((r) => !shown.has(r))];
}

/** Why a slot is taken, in words. */
export function whyText(w: { rule: MinerRule | null; badge: boolean }): string {
  if (w.badge) return 'Earning a badge';
  if (w.rule === null) return 'Fill empty slots';
  return RULES.find((r) => r.value === w.rule)?.label ?? 'Watch rules';
}

/** Your follows take part ("Use my follows"). */
export function usesFollows(source: MineSource): boolean {
  return source !== 'list';
}

/** What "Use my follows" writes: your list then your follows, or your list alone. */
export function sourceFor(follows: boolean): MineSource {
  return follows ? 'listAndFollows' : 'list';
}

/** The choice from before V116-07: follows only, so a list kept from before isn't mined. */
export function listIgnored(source: MineSource, listed: number): boolean {
  return source === 'follows' && listed > 0;
}
