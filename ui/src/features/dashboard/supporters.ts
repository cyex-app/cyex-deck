// V114-21 Subscribers and the Bits leaderboard: what a row says, search over what is
// loaded, and the periods. Pure, so it runs under the UI tests.

import type { DashBitsPeriod } from '../../ipc/bindings/DashBitsPeriod';
import type { DashSub } from '../../ipc/bindings/DashSub';
import { byText, type Sort, type SortKey, sortRows } from '../../lib/sort.ts';

/** "Tier 1" to "Tier 3" from Twitch's 1000 / 2000 / 3000. */
export function tierLabel(tier: string): string {
  const n = Number(tier) / 1000;
  return Number.isInteger(n) && n >= 1 && n <= 3 ? `Tier ${n}` : 'Sub';
}

/** The tier as a number to sort by (unknown last). */
const tierRank = (s: DashSub): number => {
  const n = Number(s.tier) / 1000;
  return Number.isInteger(n) ? n : 0;
};

/** The name Twitch shows, falling back to the login. */
export const subName = (s: DashSub): string => s.userName || s.userLogin;

/** "Gifted by Name", or empty for a sub they bought themselves. */
export function giftLine(s: DashSub): string {
  if (!s.isGift) return '';
  const who = s.gifterName || s.gifterLogin;
  return who ? `Gifted by ${who}` : 'Gifted';
}

export const SUB_SORTS: readonly SortKey<'tier' | 'name'>[] = [
  { value: 'tier', label: 'Tier', desc: true, words: ['Tier 1 first', 'Highest tier first'] },
  { value: 'name', label: 'A–Z', desc: false, words: ['A to Z', 'Z to A'] },
];
/** Twitch's own order to start with; the sort is off until picked. */
export type SubSort = Sort<'tier' | 'name'> | null;

/** What shows: the search over name, login and gifter, then the order. */
export function shownSubs(list: readonly DashSub[], query: string, sort: SubSort, giftsOnly = false): DashSub[] {
  const q = query.trim().toLowerCase();
  let rows = giftsOnly ? list.filter((s) => s.isGift) : [...list];
  if (q) {
    rows = rows.filter((s) =>
      [s.userLogin, s.userName, s.gifterLogin, s.gifterName].some((t) => t.toLowerCase().includes(q)),
    );
  }
  if (!sort) return rows;
  return sortRows(rows, sort, { tier: (a, b) => tierRank(a) - tierRank(b), name: (a, b) => byText(subName(a), subName(b)) }, (a, b) =>
    byText(subName(a), subName(b)),
  );
}

export const PERIODS: readonly { value: DashBitsPeriod; label: string }[] = [
  { value: 'week', label: 'Week' },
  { value: 'month', label: 'Month' },
  { value: 'year', label: 'Year' },
  { value: 'all', label: 'All time' },
];

/** Twitch counts day, week, month and year in Pacific time. */
export const PERIOD_NOTE = 'Weeks, months and years follow Pacific time.';
