import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { ShopTier } from '../../ipc/bindings/ShopTier';
import {
  askProblem,
  badgeNow,
  badgesFor,
  emotePlays,
  benefitLine,
  bundleOf,
  checkoutOf,
  chips,
  closestMonths,
  dealFor,
  giftProgress,
  headerVisible,
  lengthOptions,
  listText,
  money,
  parseGift,
  partLine,
  primaryLabel,
  subBadgeLine,
  tierPriceText,
  times,
} from './shop.ts';

const chf = (total: number) => ({ currency: 'CHF', exponent: 2, total });

test('prices: currency first, cyex number rules', () => {
  assert.equal(money(chf(699)), 'CHF 6,99');
  assert.equal(money(chf(123456)), 'CHF 1.234,56');
  assert.equal(money(chf(5)), 'CHF 0,05');
  assert.equal(money({ currency: 'JPY', exponent: 0, total: 700 }), 'JPY 700');
  assert.equal(money({ currency: 'USD', exponent: 2, total: 499 }, true), 'USD 4,99 plus tax');
  assert.equal(money(times(chf(699), 10, 5)), 'CHF 66,41');
});

test('SG10 each part that didn’t load has its own short line', () => {
  assert.equal(partLine('standing'), 'Can’t read your sub right now.');
  assert.equal(partLine('offers'), 'Prices didn’t load. They’re on Twitch’s page.');
  assert.equal(partLine('bundles'), 'Bundle prices didn’t load. They’re on Twitch’s page.');
});

test('primary label', () => {
  assert.equal(primaryLabel(chf(699)), 'Continue · CHF 6,99');
  assert.equal(primaryLabel(null), 'Continue on Twitch');
});

test('chips stay inside Twitch’s min and max', () => {
  assert.deepEqual(chips(1, 100), [1, 5, 10, 20, 50, 100]);
  assert.deepEqual(chips(1, 20), [1, 5, 10, 20]);
  assert.deepEqual(chips(5, 50), [5, 10, 20, 50]);
});

test('the deal whose range holds the amount', () => {
  const deals = [
    { name: 'Bundle', min: 20, max: 99, percent: 5 },
    { name: 'Be the hero', min: 100, max: 100, percent: 10 },
  ];
  assert.equal(dealFor(deals, 10), null);
  assert.equal(dealFor(deals, 20)?.percent, 5);
  assert.equal(dealFor(deals, 100)?.name, 'Be the hero');
});

test('/gift lines', () => {
  assert.deepEqual(parseGift(''), { tab: 'gift', mode: 'community' });
  assert.deepEqual(parseGift('5'), { tab: 'gift', mode: 'community', count: 5 });
  assert.deepEqual(parseGift('@Some_One'), { tab: 'gift', mode: 'person', recipient: 'some_one' });
  assert.deepEqual(parseGift('some_one 6'), { tab: 'gift', mode: 'person', recipient: 'some_one', months: 6 });
  assert.deepEqual(parseGift('0'), { error: 'Gift at least 1 sub.' });
  assert.deepEqual(parseGift('no-way'), { error: 'no-way isn’t a Twitch name.' });
  assert.deepEqual(parseGift('x six'), { error: 'Months is a number: /gift name 6' });
});

const tier = (over: Partial<ShopTier> = {}): ShopTier => ({
  productId: 'p1',
  product: 'mockchan',
  tier: '1000',
  emotes: [],
  modifiers: [],
  adFree: true,
  gifs: false,
  offers: [],
  giftMonths: [1, 6, 12].map((m) => ({ id: `g${m}`, months: m, price: chf(699 * m), percent: null })),
  community: { price: chf(699), min: 1, max: 100, deals: [] },
  canGift: true,
  ...over,
});

test('what doesn’t fit once the shop is known', () => {
  assert.equal(askProblem({ tab: 'gift', count: 101 }, tier()), 'Gifts here go from 1 to 100.');
  assert.equal(askProblem({ tab: 'gift', count: 100 }, tier()), null);
  assert.equal(askProblem({ tab: 'gift', recipient: 'x', months: 3 }, tier()), 'They can get 1, 6 or 12 months here.');
  assert.equal(askProblem({ tab: 'gift', recipient: 'x', months: 6 }, tier()), null);
  assert.equal(listText([1]), '1');
  assert.equal(listText([1, 6]), '1 or 6');
});

test('header visibility', () => {
  assert.equal(headerVisible(null, false, true), false);
  assert.equal(headerVisible('1', false, true), false, 'GQL sign-in only');
  assert.equal(headerVisible('1', true, true), true);
  assert.equal(headerVisible('1', true, false), false, 'no subs');
  assert.equal(headerVisible('1', true, undefined), false, 'not known yet');
});

test('checkout from the selection', () => {
  const pick = { months: 3, count: 5, recipient: 'some_one', anonymous: true };
  assert.deepEqual(checkoutOf('subscribe', 'community', pick), { kind: 'self', months: 3 });
  assert.deepEqual(checkoutOf('gift', 'community', pick), { kind: 'community', count: 5, anonymous: true });
  assert.deepEqual(checkoutOf('gift', 'person', pick), { kind: 'person', recipient: 'some_one', months: 3, anonymous: true });
});

test('benefit lines', () => {
  const t1 = tier({ emotes: Array.from({ length: 59 }, (_, i) => ({ id: `${i}`, token: 'x', animated: false })) });
  const t2 = tier({ tier: '2000', emotes: Array.from({ length: 4 }, (_, i) => ({ id: `${i}`, token: 'x', animated: false })) });
  const t3 = tier({ tier: '3000', gifs: true, emotes: [{ id: 'a', token: 'x', animated: false }] });
  const all = [t1, t2, t3];
  assert.equal(benefitLine(t1, all), '59 emotes, ad-free, badge');
  assert.equal(benefitLine(t2, all), '4 more emotes, plus Tier 1');
  assert.equal(benefitLine(t3, all), '1 more emote, GIFs, plus Tiers 1 to 2');
});

const badge = (at: number, tier = 1, title = `${at}`) => ({ at, tier, title, image: '' });

test('gift badge progress', () => {
  const b = [1, 5, 10, 25].map((n) => badge(n));
  assert.equal(giftProgress(7, b), 'You’ve given 7 gifts here. 3 more for the next badge.');
  assert.equal(giftProgress(0, b), 'You’ve given 0 gifts here. 1 more for the next badge.');
  assert.equal(giftProgress(1, b), 'You’ve given 1 gift here. 4 more for the next badge.');
  assert.equal(giftProgress(30, b), 'You’ve given 30 gifts here. That’s every gift badge.');
});

test('sub badge progress', () => {
  const b = [badge(0, 1, 'Subscriber'), badge(3, 1, '3-Month'), badge(6, 1, '6-Month'), badge(3, 2, 'T2')];
  assert.deepEqual(badgesFor(b, 2).map((x) => x.title), ['T2']);
  assert.deepEqual(badgesFor(b, 3).length, 3, 'tier 3 falls back to tier 1');
  const t1 = badgesFor(b, 1);
  assert.equal(badgeNow(t1, 4), 1);
  assert.equal(badgeNow(t1, null), -1);
  assert.equal(subBadgeLine(t1, 4), 'You have 3-Month. 2 months to the next.');
  assert.equal(subBadgeLine(t1, 5), 'You have 3-Month. 1 month to the next.');
  assert.equal(subBadgeLine(t1, 14), 'You have 6-Month.');
  assert.equal(subBadgeLine(t1, null), 'Your first badge comes with your first month.');
});

// V116-SG13 Shaped like tools/mock/subs.mjs "full" (USD there; CHF here): the offers' own totals.
const usd = (total: number) => ({ currency: 'USD', exponent: 2, total });
const offer = (months: number, total: number, percent: number | null = null) => ({ id: `o${months}`, months, price: usd(total), percent });
const t1 = tier({
  offers: [offer(1, 599), offer(3, 1617, 10), offer(6, 3055, 15)],
  giftMonths: [offer(1, 699), offer(6, 4194), offer(12, 8388)],
  community: { price: usd(599), min: 1, max: 100, deals: [{ name: 'Bundle', min: 20, max: 99, percent: 5 }, { name: 'Be the hero', min: 100, max: 100, percent: 10 }] },
});
const t2 = tier({ tier: '2000', offers: [offer(1, 999)], giftMonths: [offer(1, 1099)], community: { price: usd(999), min: 1, max: 100, deals: [] } });

test('SG13 closest length: the nearest offered, a tie goes to the shorter', () => {
  assert.equal(closestMonths(6, [1, 3]), 3);
  assert.equal(closestMonths(2, [1, 3]), 1);
  assert.equal(closestMonths(12, [1]), 1);
  assert.equal(closestMonths(3, [1, 3, 6]), 3);
  assert.equal(closestMonths(5, []), 5);
});

test('SG13 length options: labels only, the saving as a tag', () => {
  assert.deepEqual(lengthOptions(t1.offers), [
    { value: 1, label: '1 month' },
    { value: 3, label: '3 months', tag: '−10 %' },
    { value: 6, label: '6 months', tag: '−15 %' },
  ]);
});

test('SG13 subscribe: each tier shows the total for the picked length', () => {
  const self = (months: number, priceless = false) => ({ kind: 'self' as const, months, priceless });
  assert.equal(tierPriceText(t1, self(1)), 'USD 5,99');
  assert.equal(tierPriceText(t1, self(3)), 'USD 16,17');
  assert.equal(tierPriceText(t1, self(6), true), 'USD 30,55 plus tax');
  assert.equal(tierPriceText(t2, self(3)), 'Only 1 month');
  assert.equal(tierPriceText(tier({ offers: [offer(1, 1), offer(6, 6)] }), self(3)), 'Not for 3 months');
  assert.equal(tierPriceText(tier(), self(1, true)), '');
  assert.equal(tierPriceText(tier(), self(1, false)), 'Not sold here');
});

test('SG13 gift to one person: the months offer’s own price', () => {
  const person = (months: number) => ({ kind: 'person' as const, months });
  assert.equal(tierPriceText(t1, person(1)), 'USD 6,99');
  assert.equal(tierPriceText(t1, person(12)), 'USD 83,88');
  assert.equal(tierPriceText(t2, person(12)), 'Only 1 month');
  assert.equal(tierPriceText(tier({ giftMonths: [] }), person(1)), '');
});

test('SG13 community: the bundle total for the amount, each tier its own deals', () => {
  const n = (count: number) => ({ kind: 'community' as const, count });
  assert.equal(tierPriceText(t1, n(5)), 'USD 29,95');
  assert.equal(tierPriceText(t1, n(20)), 'USD 113,81');
  assert.equal(tierPriceText(t1, n(100)), 'USD 539,10');
  assert.equal(tierPriceText(t2, n(20)), 'USD 199,80');
  assert.equal(tierPriceText(t1, n(101)), 'From 1 to 100');
  assert.equal(tierPriceText(tier({ community: null }), n(5)), '');
  assert.equal(bundleOf(null, 5), null);
  assert.equal(tierPriceText(tier({ community: { price: chf(123456), min: 1, max: 1000, deals: [] } }), n(1000)), 'CHF 1.234.560,00');
});

// V116-32
test("emotePlays: animated moves unless still, a hover plays it", () => {
  assert.equal(emotePlays(true, false, false), true);
  assert.equal(emotePlays(true, true, false), false);
  assert.equal(emotePlays(true, true, true), true);
  assert.equal(emotePlays(false, false, true), false);
});
