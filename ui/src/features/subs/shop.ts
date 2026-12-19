// V116-SG The Subscribe and Gift pop-up's words and numbers: prices, gift chips, deals, the
// /sub and /gift lines, the header's visibility and the checkout the primary button opens.

import type { Checkout } from '../../ipc/bindings/Checkout';
import type { ShopBadge } from '../../ipc/bindings/ShopBadge';
import type { ShopCommunity } from '../../ipc/bindings/ShopCommunity';
import type { ShopDeal } from '../../ipc/bindings/ShopDeal';
import type { ShopOffer } from '../../ipc/bindings/ShopOffer';
import type { ShopPart } from '../../ipc/bindings/ShopPart';
import type { ShopPrice } from '../../ipc/bindings/ShopPrice';
import type { ShopTier } from '../../ipc/bindings/ShopTier';
import { months as monthsText } from './labels.ts';

/** "CHF 6,99", "CHF 1.234,56", "JPY 700": currency first, cyex number rules (3.13). */
export function money(p: ShopPrice, plusTax = false): string {
  const neg = p.total < 0;
  const minor = Math.abs(Math.round(p.total));
  const scale = 10 ** p.exponent;
  const whole = String(Math.trunc(minor / scale)).replace(/\B(?=(\d{3})+$)/g, '.');
  const frac = p.exponent > 0 ? `,${String(minor % scale).padStart(p.exponent, '0')}` : '';
  return `${p.currency} ${neg ? '-' : ''}${whole}${frac}${plusTax ? ' plus tax' : ''}`;
}

/** `p` times `n`, less `percent`. */
export function times(p: ShopPrice, n: number, percent = 0): ShopPrice {
  return { ...p, total: Math.round((p.total * n * (100 - percent)) / 100) };
}

export const GIFT_CHIPS = [1, 5, 10, 20, 50, 100] as const;

/** The amount chips Twitch allows here. */
export function chips(min: number, max: number): number[] {
  return GIFT_CHIPS.filter((n) => n >= min && n <= max);
}

/** The best deal that holds `n` gifts. */
export function dealFor(deals: readonly ShopDeal[], n: number): ShopDeal | null {
  return deals.filter((d) => n >= d.min && n <= d.max).sort((a, b) => b.percent - a.percent)[0] ?? null;
}

/** "1, 6 or 12". */
export function listText(ns: readonly number[]): string {
  if (ns.length <= 1) return ns.join('');
  return `${ns.slice(0, -1).join(', ')} or ${ns[ns.length - 1]}`;
}

/** V116-SG13 The length nearest `want` among `offered` (a tie goes to the shorter); `want` when none. */
export function closestMonths(want: number, offered: readonly number[]): number {
  if (offered.length === 0 || offered.includes(want)) return want;
  return [...offered].sort((a, b) => Math.abs(a - want) - Math.abs(b - want) || a - b)[0];
}

/** V116-SG13 One segmented option per length: the label only, Twitch's saving as a tag. */
export function lengthOptions(offers: readonly ShopOffer[]): { value: number; label: string; tag?: string }[] {
  return offers.map((o) => ({ value: o.months, label: monthsText(o.months), ...(o.percent ? { tag: `−${o.percent} %` } : {}) }));
}

/** What the tier rows price: subscribe for `months`, gift `months` to one person, or `count` community gifts. */
export type TierPick =
  | { kind: 'self'; months: number; priceless: boolean }
  | { kind: 'person'; months: number }
  | { kind: 'community'; count: number };

/** The bundle total of `n` community gifts of a tier, its own deal applied. */
export function bundleOf(c: ShopCommunity | null, n: number): ShopPrice | null {
  if (!c?.price) return null;
  return times(c.price, n, dealFor(c.deals, n)?.percent ?? 0);
}

/** V116-SG13 A tier row's price for what's picked: the total Twitch charges, or why there's none. */
export function tierPriceText(t: ShopTier, pick: TierPick, plusTax = false): string {
  if (pick.kind === 'community') {
    const c = t.community;
    if (!c) return '';
    if (pick.count < c.min || pick.count > c.max) return `From ${c.min} to ${c.max}`;
    const p = bundleOf(c, pick.count);
    return p ? money(p, plusTax) : '';
  }
  const offers = pick.kind === 'self' ? t.offers : t.giftMonths;
  if (offers.length === 0) return pick.kind === 'self' && !pick.priceless ? 'Not sold here' : '';
  const o = offers.find((x) => x.months === pick.months);
  if (!o) return offers.length === 1 ? `Only ${monthsText(offers[0].months)}` : `Not for ${monthsText(pick.months)}`;
  return o.price ? money(o.price, plusTax) : '';
}

export function primaryLabel(price: ShopPrice | null, plusTax = false): string {
  return price ? `Continue · ${money(price, plusTax)}` : 'Continue on Twitch';
}

/** V116-SG1 The header's buttons: only with Twitch's own sign-in and a channel that sells subs. */
export function headerVisible(account: string | null, twitchSignIn: boolean, sells: boolean | undefined): boolean {
  return account !== null && twitchSignIn && sells === true;
}

/** V116-SG10 The line for a part of the pop-up that didn't load; the rest still works. */
export function partLine(part: ShopPart): string {
  switch (part) {
    case 'standing':
      return 'Can’t read your sub right now.';
    case 'offers':
      return 'Prices didn’t load. They’re on Twitch’s page.';
    case 'bundles':
      return 'Bundle prices didn’t load. They’re on Twitch’s page.';
  }
}

export type ShopTab = 'subscribe' | 'gift';
export type GiftMode = 'community' | 'person';

/** What a /sub or /gift line asks for. */
export interface ShopAsk {
  tab: ShopTab;
  mode?: GiftMode;
  count?: number;
  recipient?: string;
  months?: number;
}

const LOGIN = /^[a-z0-9_]{1,25}$/;

/** `/gift` arguments: nothing, a count, or a name and months. An error is a chat line. */
export function parseGift(args: string): ShopAsk | { error: string } {
  const words = args.trim().split(/\s+/).filter(Boolean);
  if (words.length === 0) return { tab: 'gift', mode: 'community' };
  const [first, second] = words;
  if (/^\d+$/.test(first)) {
    const count = Number(first);
    if (count < 1) return { error: 'Gift at least 1 sub.' };
    return { tab: 'gift', mode: 'community', count };
  }
  const recipient = first.replace(/^@/, '').toLowerCase();
  if (!LOGIN.test(recipient)) return { error: `${first} isn’t a Twitch name.` };
  if (second !== undefined && !/^\d+$/.test(second)) return { error: 'Months is a number: /gift name 6' };
  return { tab: 'gift', mode: 'person', recipient, ...(second ? { months: Number(second) } : {}) };
}

/** What doesn't fit once the shop is known (a chat-style line in the pop-up), else null. */
export function askProblem(ask: ShopAsk, tier: ShopTier | undefined): string | null {
  if (!tier) return null;
  if (ask.count !== undefined && tier.community) {
    const { min, max } = tier.community;
    if (ask.count < min || ask.count > max) return `Gifts here go from ${min} to ${max}.`;
  }
  if (ask.months !== undefined && tier.giftMonths.length) {
    const offered = tier.giftMonths.map((o) => o.months);
    if (!offered.includes(ask.months)) return `They can get ${listText(offered)} months here.`;
  }
  return null;
}

/** The products page the primary button opens. */
export function checkoutOf(
  tab: ShopTab,
  mode: GiftMode,
  pick: { months: number; count: number; recipient: string; anonymous: boolean },
): Checkout {
  if (tab === 'subscribe') return { kind: 'self', months: pick.months };
  if (mode === 'community') return { kind: 'community', count: pick.count, anonymous: pick.anonymous };
  return { kind: 'person', recipient: pick.recipient, months: pick.months, anonymous: pick.anonymous };
}

/** One line on what a tier brings. Higher tiers include the lower ones' emotes. */
export function benefitLine(tier: ShopTier, tiers: readonly ShopTier[]): string {
  const n = tier.emotes.length;
  const lower = tiers.filter((t) => t.tier < tier.tier);
  const parts: string[] = [];
  if (lower.length === 0) {
    parts.push(n === 1 ? '1 emote' : `${n} emotes`);
    if (tier.adFree) parts.push('ad-free');
    parts.push('badge');
  } else {
    parts.push(n === 1 ? '1 more emote' : `${n} more emotes`);
    if (tier.gifs) parts.push('GIFs');
    parts.push(`plus ${lower.length === 1 ? 'Tier 1' : `Tiers 1 to ${lower.length}`}`);
  }
  return parts.join(', ');
}

/** V116-SG extra 1 "You've given 7 gifts here. 3 more for the next badge." */
export function giftProgress(given: number, badges: readonly ShopBadge[]): string {
  const gifts = given === 1 ? '1 gift' : `${given} gifts`;
  const next = badges.map((b) => b.at).filter((at) => at > given).sort((a, b) => a - b)[0];
  if (next === undefined) return badges.length ? `You’ve given ${gifts} here. That’s every gift badge.` : `You’ve given ${gifts} here.`;
  const left = next - given;
  return `You’ve given ${gifts} here. ${left} more for the next badge.`;
}

/** V116-SG extra 2 The sub badges of one tier (tier 1's when it has none of its own). */
export function badgesFor(badges: readonly ShopBadge[], tier: number): ShopBadge[] {
  const own = badges.filter((b) => b.tier === tier);
  return own.length ? own : badges.filter((b) => b.tier === 1);
}

/** The badge you hold at `months`: the last one at or below it; -1 for none. */
export function badgeNow(badges: readonly ShopBadge[], months: number | null): number {
  if (months === null) return -1;
  let at = -1;
  badges.forEach((b, i) => {
    if (b.at <= months) at = i;
  });
  return at;
}

/** "Sub badge: 1-Year. 3 months to the next." / "First badge with your first month." */
export function subBadgeLine(badges: readonly ShopBadge[], months: number | null): string {
  const i = badgeNow(badges, months);
  if (i < 0) return 'Your first badge comes with your first month.';
  const next = badges[i + 1];
  if (!next || months === null) return `You have ${badges[i].title || 'the last badge'}.`;
  const left = next.at - months;
  return `You have ${badges[i].title || 'a badge'}. ${left === 1 ? '1 month' : `${left} months`} to the next.`;
}

/** A Twitch emote picture. */
export function emoteUrl(id: string, animated: boolean, dark: boolean, scale: '1.0' | '2.0' | '3.0' = '2.0'): string {
  return `https://static-cdn.jtvnw.net/emoticons/v2/${encodeURIComponent(id)}/${animated ? 'default' : 'static'}/${dark ? 'dark' : 'light'}/${scale}`;
}

/** V116-32 Whether a shop emote plays: an animated one always does, as in chat, unless motion is
 *  reduced (OS setting) or chat's "only while focused" has it still: then only under the pointer. */
export function emotePlays(animated: boolean, still: boolean, hovered: boolean): boolean {
  return animated && (!still || hovered);
}

/** Remembered per account on this PC (V116-SG5). */
const ANON_KEY = 'cyex.subs.giftAnonymous';

export function giftAnonymous(account: string): boolean {
  try {
    const v: unknown = JSON.parse(localStorage.getItem(ANON_KEY) ?? '[]');
    return Array.isArray(v) && v.includes(account);
  } catch {
    return false;
  }
}

export function setGiftAnonymous(account: string, on: boolean): void {
  try {
    const v: unknown = JSON.parse(localStorage.getItem(ANON_KEY) ?? '[]');
    const list = Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string' && x !== account) : [];
    if (on) list.push(account);
    localStorage.setItem(ANON_KEY, JSON.stringify(list.slice(-50)));
  } catch {
    // Storage off: not remembered.
  }
}
