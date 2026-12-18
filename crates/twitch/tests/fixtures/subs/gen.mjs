// Builds the anonymised V116-SG fixtures (channel "mockchan"). Run: node gen.mjs
import { writeFileSync } from 'node:fs';
const price = (total, cur = 'CHF') => ({ currency: cur, exponent: 2, price: total, total });
const offer = (id, months, total, opts = {}) => ({
  id, tagBindings: [], quantity: opts.quantity ?? { min: 1, max: 1 },
  listing: opts.credit ? { chargeModel: { internal: null } } : { chargeModel: { internal: { previewPrice: price(total, opts.cur), plan: { interval: { duration: months, unit: 'MONTHS' } } } } },
  promotion: opts.percent ? { name: 'Multi-month', promoDisplay: { discountPercent: opts.percent } } : null,
  ...(opts.promotions ? { promotions: opts.promotions } : {}),
});
const emote = (i, anim = false) => ({ id: `e${i}`, token: `mockEmote${i}`, assetType: anim ? 'ANIMATED' : 'STATIC' });
const badge = (set, v, t) => ({ setID: set, version: String(v), title: t, imageURL: `https://static-cdn.jtvnw.net/badges/v1/${set}-${v}/2` });
function shop(signedIn) {
  const cur = signedIn ? 'USD' : 'CHF';
  const t = (tier, name, emotes, mods, opts) => ({
    id: `p${tier}`, name, tier: String(tier), hasAdFree: true, hasGifs: tier === 3000,
    emotes, emoteModifiers: mods,
    self: signedIn ? { canGiftInChannel: true } : null,
    offers: signedIn ? opts.offers : null,
    gifting: { standard: opts.standard.map((o) => ({ offer: o })), community: signedIn ? opts.community : null },
  });
  return { data: {
    requestInfo: { countryCode: signedIn ? 'US' : 'CH' },
    currentUser: signedIn ? { id: '2', hasPrime: true, subscriptionSettings: { isGiftCountHidden: false } } : null,
    badges: [badge('sub-gifter', 1, '1 Gift'), badge('sub-gifter', 5, '5 Gifts'), badge('sub-gifter', 10, '10 Gifts'), badge('sub-gifter', 25, '25 Gifts'), badge('premium', 1, 'Prime')],
    user: {
      id: '1', login: 'mockchan', displayName: 'MockChan', profileImageURL: null,
      liveFollowerGiftRecipientsCount: signedIn ? 1234 : null,
      broadcastBadges: [badge('subscriber', 0, 'Subscriber'), badge('subscriber', 3, '3-Month'), badge('subscriber', 12, '1-Year'), badge('subscriber', 6, '6-Month'), badge('subscriber', 2003, 'T2 3-Month')],
      self: signedIn ? {
        subscriptionBenefit: { tier: '1000', endsAt: null, renewsAt: '2027-01-04T00:00:00Z', purchasedWithPrime: false, platform: 'WEB', isDNRd: false, gift: null },
        subscriptionTenure: { months: 14 }, streak: { months: 6 }, canPrimeSubscribe: true, subscriptionGiftCount: 7,
      } : null,
      subscriptionProducts: [
        t(3000, 'mockchan_3000', [emote(30)], [], { offers: [], standard: [offer('g3-1', 1, 2999, { cur })], community: null }),
        t(1000, 'mockchan', [emote(1), emote(2), emote(3, true)], [], {
          offers: [offer('s1-1', 1, 599, { cur }), offer('s1-3', 3, 1617, { cur, percent: 10 }), offer('s1-6', 6, 3055, { cur, percent: 15 })],
          standard: [offer('g1-1', 1, 699, { cur }), offer('g1-12', 12, 7188, { cur }), offer('g1-6', 6, 4194, { cur }), offer('g1-6b', 6, 4194, { cur }), offer('credit', 1, 0, { credit: true })],
          community: { offer: offer('c1', 1, 599, { cur, quantity: { min: 1, max: 100 }, promotions: [
            { name: 'Bundle', promoDisplay: { discountPercent: 5 }, quantity: { min: 20, max: 99 } },
            { name: 'Be the hero', promoDisplay: { discountPercent: 10 }, quantity: { min: 100, max: 100 } },
          ] }) },
        }),
        t(2000, 'mockchan_2000', [emote(20), emote(21)], [{ code: 'HF', name: 'Flipped' }], { offers: [offer('s2-1', 1, 999, { cur })], standard: [offer('g2-1', 1, 1099, { cur })], community: null }),
      ],
    },
  } };
}
writeFileSync('signed_out.json', JSON.stringify(shop(false), null, 1));
writeFileSync('signed_in.json', JSON.stringify(shop(true), null, 1));
