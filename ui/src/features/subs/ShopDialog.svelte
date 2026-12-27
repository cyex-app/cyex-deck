<!-- V116-SG3 Subscribe and gift from the app: one pop-up with two tabs. The app only reads;
     the primary button opens Twitch's own checkout page in the account's Twitch window
     (V116-SG7) and the app reads again afterwards (V116-SG8). The chat menu's smaller
     Subscribe dialog (1.28, SubDialog) stays as it is. -->
<script lang="ts">
  import { frosted } from '../../design/glass';
  import { onDestroy, untrack } from 'svelte';

  import Avatar from '../../components/Avatar.svelte';
  import Button from '../../components/Button.svelte';
  import ConfirmButton from '../../components/ConfirmButton.svelte';
  import Dialog from '../../components/Dialog.svelte';
  import Loading from '../../components/Loading.svelte';
  import NumberField from '../../components/NumberField.svelte';
  import Segmented from '../../components/Segmented.svelte';
  import Toggle from '../../components/Toggle.svelte';
  import { radioKey } from '../../components/select';
  import type { Shop } from '../../ipc/bindings/Shop';
  import type { ShopPrice } from '../../ipc/bindings/ShopPrice';
  import type { ShopTier } from '../../ipc/bindings/ShopTier';
  import type { ShopUser } from '../../ipc/bindings/ShopUser';
  import { subsIpc } from '../../ipc/subs';
  import { errorText } from '../../lib/errors';
  import { formatNumber } from '../../lib/format';
  import { everyShown } from '../../lib/awake';
  import { toast } from '../../lib/toast.svelte';
  import { gate } from '../../lib/gate.svelte';
  import { months as monthsText, standing, tierLabel } from './labels';
  import type { TierPick } from './shop';
  import {
    askProblem,
    badgeNow,
    badgesFor,
    benefitLine,
    checkoutOf,
    bundleOf,
    chips,
    closestMonths,
    dealFor,
    giftAnonymous,
    giftProgress,
    lengthOptions,
    partLine,
    primaryLabel,
    setGiftAnonymous,
    subBadgeLine,
    tierPriceText,
    type GiftMode,
    type ShopTab,
  } from './shop';
  import ShopBadges from './ShopBadges.svelte';
  import ShopEmotes from './ShopEmotes.svelte';
  import { shopState, type ShopOpen } from './shopState.svelte';

  let { open }: { open: ShopOpen } = $props();
  shopState.follow();
  const account = $derived(open.account);
  const login = $derived(open.login);
  /** What opened it: read once (the pop-up is re-made for a new open). */
  const first = untrack(() => open);

  let shop = $state<Shop | null>(null);
  let error = $state('');
  let note = $state(first.note ?? '');
  let tab = $state<ShopTab>(first.ask.tab);
  let mode = $state<GiftMode>(first.ask.mode ?? 'community');
  let tierKey = $state('1000');
  let selfMonths = $state(1);
  let count = $state(first.ask.count ?? 5);
  let other = $state(false);
  let recipient = $state(first.ask.recipient ?? '');
  let person = $state<ShopUser | null>(null);
  let giftMonths = $state(first.ask.months ?? 1);
  let anonymous = $state(giftAnonymous(first.account));
  let canGiftPerson = $state<boolean | null>(null);
  let emotes = $state(false);
  let waiting = $state(false);

  const tiers = $derived(shop?.tiers ?? []);
  const tier = $derived<ShopTier | undefined>(tiers.find((t) => t.tier === tierKey) ?? tiers[0]);
  const sub = $derived(shop?.sub ?? null);
  const mobile = $derived(!!sub && (sub.platform === 'IOS' || sub.platform === 'ANDROID'));
  /** No tier has a self-sub price for this token: everything is priced on Twitch's page. */
  const priceless = $derived(tiers.every((t) => t.offers.length === 0));
  const plusTax = $derived(shop ? !shop.taxIncluded : false);
  const name = $derived(shop ? (shop.name || shop.login) : login);

  // ---- loading ----

  async function load() {
    error = '';
    try {
      const s = await subsIpc.shop(account, login);
      if (!s) {
        error = 'That channel is gone.';
        return;
      }
      const first = !shop;
      shop = s;
      shopState.subbed[`${account}:${login}`] = s.sub?.tier ?? null;
      if (first) settle(s);
    } catch (e) {
      error = errorText(e) || 'Can’t load subs right now.';
    }
  }

  /** First read: the tier, lengths and anything the command asked for. */
  function settle(s: Shop) {
    if (s.tiers.length === 0) {
      error = 'This channel doesn’t have subs.';
      return;
    }
    const current = s.sub?.tier;
    // Subscribe: the next tier up when subbed, else tier 1. Gift: tier 1.
    const up = current ? s.tiers.find((t) => t.tier > current && t.offers.length) : undefined;
    tierKey = (tab === 'subscribe' ? up?.tier : undefined) ?? s.tiers[0].tier;
    pickSelfMonths();
    const t = s.tiers.find((x) => x.tier === tierKey);
    note = note || (askProblem(first.ask, s.tiers[0]) ?? '');
    if (first.ask.count === undefined && t?.community) count = chips(t.community.min, t.community.max)[1] ?? t.community.min;
    if (first.ask.months === undefined || !t?.giftMonths.some((o) => o.months === first.ask.months)) giftMonths = t?.giftMonths[0]?.months ?? 1;
    if (first.ask.count !== undefined && t?.community && !chips(t.community.min, t.community.max).includes(first.ask.count)) other = true;
    if (recipient) void checkPerson();
  }

  /** V116-SG13 A tier that doesn't offer the picked length moves to the closest one it does. */
  function pickSelfMonths() {
    const t = tiers.find((x) => x.tier === tierKey);
    if (t) selfMonths = closestMonths(selfMonths, t.offers.map((o) => o.months));
  }

  $effect(() => {
    void load();
  });

  // ---- tiers ----

  /** Your tier now: can't be bought again here. */
  function isCurrent(t: ShopTier) {
    return tab === 'subscribe' && sub?.tier === t.tier;
  }

  function sellable(t: ShopTier) {
    if (tab === 'subscribe') return !isCurrent(t) && (priceless || t.offers.length > 0);
    return mode === 'community' ? true : t.canGift !== false;
  }

  function pickTier(t: ShopTier) {
    if (!sellable(t)) return;
    tierKey = t.tier;
    pickSelfMonths();
    giftMonths = closestMonths(giftMonths, t.giftMonths.map((o) => o.months));
    if (mode === 'person' && recipient) void checkPerson();
  }

  function tierKeys(e: KeyboardEvent, i: number) {
    const to = radioKey(e, i, tiers.length);
    if (to === null) return;
    e.preventDefault();
    pickTier(tiers[to]);
    ((e.currentTarget as HTMLElement).parentElement?.children[to] as HTMLElement | undefined)?.focus();
  }

  /** V116-SG13 What the tier rows price: the picked length or amount. */
  const pick = $derived<TierPick>(
    tab === 'subscribe'
      ? { kind: 'self', months: selfMonths, priceless }
      : mode === 'community'
        ? { kind: 'community', count }
        : { kind: 'person', months: giftMonths },
  );

  function tierPrice(t: ShopTier): string {
    return tierPriceText(t, pick, plusTax);
  }

  // ---- prices ----

  const selfOffer = $derived(tier?.offers.find((o) => o.months === selfMonths) ?? null);
  const giftOffer = $derived(tier?.giftMonths.find((o) => o.months === giftMonths) ?? null);
  const deal = $derived(tier?.community ? dealFor(tier.community.deals, count) : null);
  const community = $derived(tier?.community ?? null);
  const giftMin = $derived(community?.min ?? 1);
  const giftMax = $derived(community?.max ?? 100);

  const price = $derived.by<ShopPrice | null>(() => {
    if (tab === 'subscribe') return selfOffer?.price ?? null;
    if (mode === 'community') return bundleOf(community, count);
    return giftOffer?.price ?? null;
  });

  const blocked = $derived.by(() => {
    if (!shop || !tier) return true;
    if (tab === 'subscribe') return mobile || !sellable(tier);
    if (tier.canGift === false) return true;
    if (mode === 'community') return count < giftMin || count > giftMax;
    return !person || canGiftPerson === false;
  });

  // ---- one person ----

  let found = $state<ShopUser[]>([]);
  let searchTimer: ReturnType<typeof setTimeout> | undefined;
  let searchSeq = 0;

  function typed(v: string) {
    recipient = v;
    person = null;
    canGiftPerson = null;
    clearTimeout(searchTimer);
    const text = v.trim();
    if (!text) {
      found = [];
      return;
    }
    const seq = ++searchSeq;
    searchTimer = setTimeout(() => {
      subsIpc
        .searchUsers(text)
        .then((users) => seq === searchSeq && (found = users))
        .catch(() => seq === searchSeq && (found = []));
    }, 250);
  }

  function choose(u: ShopUser) {
    person = u;
    recipient = u.login;
    found = [];
    void checkPerson();
  }

  let checkSeq = 0;
  async function checkPerson() {
    if (!tier || !recipient) return;
    const seq = ++checkSeq;
    const who = recipient.trim().replace(/^@/, '').toLowerCase();
    try {
      const ok = await subsIpc.canGift(account, who, tier.productId);
      if (seq !== checkSeq) return;
      if (ok === null) {
        note = `No one called ${who}.`;
        person = null;
        canGiftPerson = null;
        return;
      }
      person ??= { id: '', login: who, name: who, avatar: null };
      canGiftPerson = ok;
    } catch {
      if (seq === checkSeq) canGiftPerson = null;
    }
  }

  // ---- checkout ----

  let stopPolls: (() => void) | undefined;
  let pollEnd = 0;
  const before = $derived(sub ? `${sub.tier}:${sub.renewsAt}:${sub.endsAt}` : '');

  function checkoutNow() {
    return checkoutOf(tab, mode, { months: tab === 'subscribe' ? selfMonths : giftMonths, count, recipient: person?.login ?? recipient, anonymous });
  }

  async function go() {
    if (!tier || blocked) return;
    try {
      const r = await subsIpc.checkout(account, tier.product, checkoutNow(), shop?.channelId ?? '', login);
      if (r === 'signIn') {
        stopPolls?.();
        waiting = false;
        signIn = 'checkout';
        signInNote = '';
        return;
      }
      signIn = null;
      waiting = true;
      watch();
    } catch (e) {
      toast.error(errorText(e));
    }
  }

  // ---- V116-SG11 Twitch's own sign-in in the account's Twitch window, once ----

  /** What waits for the sign-in: the checkout or Twitch's sub page ("More options"). */
  let signIn = $state<'checkout' | 'page' | null>(null);
  let signingIn = $state(false);
  let signInNote = $state('');
  let stepBox = $state<HTMLElement | undefined>();
  // The step can open below the fold of a long Gift tab.
  $effect(() => stepBox?.scrollIntoView({ block: 'nearest' }));

  async function signInNow() {
    if (signingIn) return;
    signingIn = true;
    signInNote = '';
    try {
      if (signIn === 'checkout' && tier) {
        if (await subsIpc.checkoutSignIn(account, tier.product, checkoutNow(), shop?.channelId ?? '', login)) {
          signIn = null;
          waiting = true;
          watch();
          return;
        }
      } else if (signIn === 'page') {
        // V116-SG14 The same window goes on to Twitch's sub page once signed in.
        if (await subsIpc.pageSignIn(account, tab === 'gift' ? 'gift' : 'subscribe', login)) {
          signIn = null;
          return;
        }
      }
      signInNote = 'Sign-in didn’t finish.';
    } catch (e) {
      signInNote = errorText(e) || 'Sign-in didn’t finish.';
    } finally {
      signingIn = false;
    }
  }

  /** V116-SG8 Every 5 s for 2 minutes, stopping at the first change. */
  function watch() {
    stopPolls?.();
    pollEnd = Date.now() + 120_000;
    stopPolls = everyShown(() => {
      if (Date.now() > pollEnd) stopPolls?.();
      else void recheck();
    }, 5_000);
  }

  async function recheck() {
    const was = before;
    await load();
    const now = shop?.sub ? `${shop.sub.tier}:${shop.sub.renewsAt}:${shop.sub.endsAt}` : '';
    if (now !== was && shop?.sub) {
      stopPolls?.();
      waiting = false;
      toast.success(`Subscribed to ${name}. ${tierLabel(shop.sub.tier)}.`);
    }
  }

  let unlisten: (() => void) | undefined;
  let unlistenChanged: (() => void) | undefined;
  void subsIpc.onTwitchClosed((a) => a === account && waiting && void recheck()).then((u) => (unlisten = u));
  // V116-38 A checkout for this channel ended: the standing reads again (a gift's too).
  void subsIpc.onChanged((c) => c.account === account && c.login === login && void recheck()).then((u) => (unlistenChanged = u));
  onDestroy(() => {
    stopPolls?.();
    clearTimeout(searchTimer);
    unlisten?.();
    unlistenChanged?.();
  });

  async function more() {
    try {
      if (!(await subsIpc.webSession(account))) {
        stopPolls?.();
        waiting = false;
        signIn = 'page';
        signInNote = '';
        return;
      }
      await subsIpc.page(account, tab === 'gift' ? 'gift' : 'subscribe', login);
    } catch (e) {
      toast.error(errorText(e));
    }
  }

  const unread = $derived(shop?.unread ?? []);

  async function prime() {
    if (!shop) return;
    try {
      await subsIpc.prime(account, shop.channelId);
      toast.success(`Subscribed to ${name} with Prime.`);
      await load();
    } catch (e) {
      toast.error(errorText(e));
    }
  }

  function setAnon(on: boolean) {
    anonymous = on;
    setGiftAnonymous(account, on);
  }

  function statusLine(): string {
    if (!shop?.signedIn) return '';
    if (!sub) return 'Not subscribed';
    const parts = [tierLabel(sub.tier)];
    if (sub.months) parts.push(monthsText(sub.months));
    if (sub.streak) parts.push(`streak ${sub.streak}`);
    parts.push(standing(sub));
    return parts.join(' · ');
  }

  const SELF_TABS = [
    { value: 'subscribe' as const, label: 'Subscribe' },
    { value: 'gift' as const, label: 'Gift' },
  ];
  const GIFT_MODES = [
    { value: 'community' as const, label: 'Community' },
    { value: 'person' as const, label: 'One person' },
  ];
</script>

<Dialog title={name} width={560} onclose={() => shopState.close()}>
  {#if error}
    <div class="state">
      <p class="err">{error}</p>
      {#if error !== 'This channel doesn’t have subs.' && error !== 'That channel is gone.'}<Button small onclick={load}>Retry</Button>{/if}
    </div>
  {:else if !shop}
    <div class="skeleton" aria-busy="true"><Loading rows={4} /></div>
  {:else if emotes}
    <ShopEmotes tiers={tiers} picked={tierKey} onback={() => (emotes = false)} />
  {:else}
    <div class="top">
      <Avatar src={shop.avatar} name={name} size={32} />
      <div class="who">
        <span class="status">{statusLine() || (unread.includes('standing') ? partLine('standing') : 'Prices for your country')}</span>
        {#if mobile}<span class="hint">Bought on your phone. Change it there.</span>{/if}
      </div>
    </div>
    {#if note}<p class="note" role="status">{note}</p>{/if}
    <!-- V116-29 Read signed out for this account (no usable Extra Twitch features): say so. -->
    {#if account && !shop.signedIn}
      <p class="note locked" role="status">
        <span>Your prices and your sub show once payments and subs are unlocked.</span>
        <Button small variant="link" onclick={() => gate.ask('pay', account)}>Unlock</Button>
      </p>
    {/if}
    <Segmented label="Subscribe or gift" options={SELF_TABS} value={tab} onchange={(v) => {
      tab = v;
      // The tier stays if it can be bought on this tab, else the first that can.
      const keep = tier && sellable(tier) ? tier : (tiers.find(sellable) ?? tiers[0]);
      if (keep) pickTier(keep);
    }} />

    {#if tab === 'gift'}
      <div class="row"><Segmented label="Who gets the subs" neutral options={GIFT_MODES} value={mode} onchange={(v) => (mode = v)} /></div>
    {/if}

    {#if tab === 'gift' && mode === 'person'}
      <div class="person">
        <label class="lbl" for="sg-recipient">Name</label>
        <input
          id="sg-recipient"
          class="field"
          autocomplete="off"
          spellcheck="false"
          placeholder="Who gets it"
          value={recipient}
          oninput={(e) => typed(e.currentTarget.value)}
          onkeydown={(e) => {
            if (e.key === 'Enter' && recipient.trim()) {
              e.preventDefault();
              found.length ? choose(found[0]) : void checkPerson();
            }
          }}
        />
        {#if found.length}
          <ul class="found" data-frost="self" use:frosted role="listbox" aria-label="People">
            {#each found as u (u.id)}
              <li role="option" aria-selected="false">
                <button onclick={() => choose(u)}><Avatar src={u.avatar} name={u.name || u.login} size={20} /><span>{u.name || u.login}</span>{#if u.name && u.name.toLowerCase() !== u.login}<span class="dim">{u.login}</span>{/if}</button>
              </li>
            {/each}
          </ul>
        {/if}
        {#if canGiftPerson === false}
          <p class="err">Can’t gift to {person?.name || recipient} here. They may be subscribed already or don’t take gifts.</p>
        {/if}
      </div>
    {/if}

    <div class="tiers" role="radiogroup" aria-label="Tier">
      {#each tiers as t, i (t.tier)}
        {@const on = t.tier === tier?.tier}
        <button
          role="radio"
          aria-checked={on}
          tabindex={on ? 0 : -1}
          class="tier"
          class:on
          disabled={!sellable(t)}
          onclick={() => pickTier(t)}
          onkeydown={(e) => tierKeys(e, i)}
        >
          <span class="dot" aria-hidden="true"></span>
          <span class="tname">{tierLabel(t.tier)}{#if tierPrice(t)}<span class="price">{` · ${tierPrice(t)}`}</span>{/if}</span>
          {#if tab === 'subscribe' && isCurrent(t)}<span class="tag">Current</span>
          {:else if tab === 'subscribe' && sub && t.tier > sub.tier && sellable(t)}<span class="tag">Upgrade</span>{/if}
          {#if tab === 'subscribe'}<span class="benefit">{benefitLine(t, tiers)}</span>{/if}
        </button>
      {/each}
    </div>

    {#if tab === 'subscribe'}
      {#if tier && tier.offers.length > 1}
        <div class="row">
          <Segmented label="Length" fill options={lengthOptions(tier.offers)} value={selfMonths} onchange={(v) => (selfMonths = v)} />
        </div>
      {/if}
      {#if selfOffer?.price && selfMonths > 1}<p class="hint">Paid every {selfMonths} months.</p>{/if}
      {#if priceless}<p class="hint">{unread.includes('offers') ? partLine('offers') : 'Price on Twitch’s page'}</p>{/if}
      <div class="links">
        <Button small variant="link" onclick={() => (emotes = true)}>See all emotes</Button>
        {#if shop.canPrime}
          <ConfirmButton label="Use my Prime sub" confirm="Click to use it here" icon="gem" onconfirm={prime} />
        {/if}
      </div>
      {#if shop.subBadges.length}
        {@const own = badgesFor(shop.subBadges, Number(tier?.tier ?? '1000') / 1000)}
        <ShopBadges
          title="Sub badges"
          line={subBadgeLine(own, sub?.months ?? null)}
          badges={own}
          held={badgeNow(own, sub?.months ?? null)}
          unit={(at) => (at === 0 ? 'New' : `${at} mo.`)}
        />
      {/if}
    {:else if mode === 'community'}
      {@const amounts = chips(giftMin, giftMax)}
      <div class="chips" role="radiogroup" aria-label="How many" style:grid-template-columns={`repeat(${amounts.length + 1}, minmax(0, 1fr))`}>
        {#each amounts as n (n)}
          {@const d = community ? dealFor(community.deals, n) : null}
          <button role="radio" aria-checked={!other && count === n} class="chip" class:on={!other && count === n} onclick={() => {
            other = false;
            count = n;
          }}>
            <span class="n">{formatNumber(n)}</span>
            {#if d}<span class="sub deal">−{d.percent} %</span>{/if}
          </button>
        {/each}
        <button role="radio" aria-checked={other} class="chip" class:on={other} onclick={() => (other = true)}><span class="n">Other</span></button>
      </div>
      {#if other}
        <div class="row other">
          <NumberField label="How many" value={count} min={giftMin} max={giftMax} steppers onchange={(v) => (count = v)} />
          <span class="hint">{formatNumber(giftMin)} to {formatNumber(giftMax)}</span>
        </div>
      {/if}
      {#if deal}<p class="hint">{deal.name || 'Bundle deal'}: −{deal.percent} %</p>{/if}
      {#if !community?.price}<p class="hint">{unread.includes('bundles') ? partLine('bundles') : 'Price on Twitch’s page'}</p>{/if}
      {#if community && (community.deals.length || shop.liveFollowers)}
        <details class="deals">
          <summary>Deals</summary>
          <ul>
            {#each community.deals as d (`${d.name}-${d.min}`)}
              <li>{d.name || 'Bundle'} · {d.min === d.max ? formatNumber(d.min) : `${formatNumber(d.min)} to ${d.max > 100000 ? 'more' : formatNumber(d.max)}`} subs · −{d.percent} %</li>
            {/each}
            {#if shop.liveFollowers}
              <li>Gift to live followers ({formatNumber(shop.liveFollowers)} watching) is on Twitch’s page.</li>
            {/if}
          </ul>
        </details>
      {/if}
    {:else}
      {#if tier && tier.giftMonths.length > 1}
        <div class="row">
          <Segmented label="Months" fill options={lengthOptions(tier.giftMonths)} value={giftMonths} onchange={(v) => (giftMonths = v)} />
        </div>
      {/if}
    {/if}

    {#if tab === 'gift'}
      <div class="row anon"><Toggle checked={anonymous} label="Gift anonymously" onchange={setAnon} /><span>Gift anonymously</span></div>
      {#if tier?.canGift === false}<p class="err">You can’t gift subs here right now.</p>{/if}
      {#if shop.giftsGiven !== null}
        <ShopBadges
          title="Gift badges"
          line={giftProgress(shop.giftsGiven, shop.giftBadges)}
          badges={shop.giftBadges}
          held={badgeNow(shop.giftBadges, shop.giftsGiven)}
          unit={(at) => formatNumber(at)}
        />
      {/if}
    {/if}

    {#if signIn}
      <div class="step" role="status" bind:this={stepBox}>
        <!-- V116-26 The same words and the same sign-in as Payments and subs on the account. -->
        <p class="step-title">Payments and subs aren’t unlocked in the app yet.</p>
        <p class="hint">One Twitch sign-in in the app’s Twitch window. It stays signed in, then Twitch’s page opens.</p>
        {#if signInNote}<p class="err">{signInNote}</p>{/if}
        <div class="row">
          <Button small variant="primary" disabled={signingIn} onclick={signInNow}>{signingIn ? 'Waiting for Twitch…' : 'Unlock'}</Button>
          <Button small variant="link" onclick={() => (signIn = null)}>Not now</Button>
        </div>
      </div>
    {/if}

    {#if waiting}
      <div class="wait" role="status">
        <span>Finish on Twitch’s page.</span>
        <Button small onclick={recheck}>Check again</Button>
      </div>
    {/if}
  {/if}

  {#snippet footer()}
    <Button variant="link" small onclick={more}>More options on Twitch</Button>
    <span class="grow"></span>
    {#if shop && !emotes && !error && !signIn && !(tab === 'subscribe' && mobile)}
      <Button variant="primary" disabled={blocked} onclick={go}>{primaryLabel(price, plusTax)}</Button>
    {/if}
  {/snippet}
</Dialog>

<style>
  .state {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .skeleton {
    min-height: 260px;
  }
  .top {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-bottom: 12px;
  }
  .who {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .status {
    color: var(--muted);
    font-size: 0.85rem;
    overflow-wrap: anywhere;
  }
  .note {
    margin: 0 0 10px;
    padding: 6px 10px;
    background: var(--surface);
    border-radius: var(--r-surface);
    font-size: 0.85rem;
  }
  .note.locked {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 4px 10px;
    color: var(--muted);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 10px;
  }
  .tiers {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin-top: 12px;
  }
  .tier {
    display: grid;
    grid-template-columns: 14px 1fr auto;
    align-items: center;
    column-gap: 8px;
    padding: 7px 10px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--r-control);
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .tier:hover:not(:disabled, .on) {
    border-color: var(--border-strong);
  }
  .tier.on {
    border-color: var(--pick-edge);
    background: var(--neutral-chip);
  }
  .tier:disabled {
    cursor: default;
    opacity: 0.6;
  }
  .dot {
    width: 12px;
    height: 12px;
    border: 1px solid var(--border-strong);
    border-radius: 50%;
  }
  .tier.on .dot {
    border: 4px solid var(--accent);
  }
  .tname {
    font-weight: 600;
    min-width: 0;
  }
  .price {
    font-weight: 400;
    color: var(--muted);
  }
  .tag {
    color: var(--dim);
    font-size: 0.78rem;
  }
  .benefit {
    grid-column: 2 / 4;
    color: var(--dim);
    font-size: 0.78rem;
  }
  .hint {
    margin: 6px 0 0;
    color: var(--dim);
    font-size: 0.78rem;
  }
  .err {
    margin: 6px 0 0;
    color: var(--red);
    font-size: 0.85rem;
  }
  .links {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 10px 0;
  }
  /* V116-SG13 One row, equal columns (set inline: the chips Twitch allows plus Other). */
  .chips {
    display: grid;
    gap: 6px;
    margin-top: 12px;
  }
  .chip {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 1px;
    padding: 6px 4px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--r-control);
    color: var(--text);
    font: inherit;
    cursor: pointer;
  }
  .chip.on {
    border-color: var(--pick-edge);
    background: var(--accent-dim);
    color: var(--accent-text);
  }
  .chip .n {
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }
  .chip .sub {
    color: var(--dim);
    font-size: 0.72rem;
    font-variant-numeric: tabular-nums;
  }
  .chip.on .sub {
    color: inherit;
  }
  .deals {
    margin-top: 10px;
  }
  .deals summary {
    cursor: pointer;
    color: var(--muted);
    font-size: 0.8rem;
    font-weight: 600;
  }
  .deals ul {
    margin: 6px 0 0;
    padding-left: 16px;
    color: var(--muted);
    font-size: 0.85rem;
  }
  .person {
    position: relative;
    margin-top: 10px;
  }
  .lbl {
    display: block;
    margin-bottom: 4px;
    color: var(--dim);
    font-size: 0.68rem;
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }
  .person .field {
    width: 100%;
  }
  .found {
    position: absolute;
    left: 0;
    right: 0;
    z-index: 2;
    max-height: 240px;
    overflow-y: auto;
    margin: 2px 0 0;
    padding: 4px;
    list-style: none;
    background: var(--elevated);
    border: 1px solid var(--border-strong);
    border-radius: var(--r-surface);
    box-shadow: var(--shadow-pop);
  }
  .found button {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 4px 6px;
    background: none;
    border: 0;
    border-radius: var(--r-inner-3);
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .found button:hover,
  .found button:focus-visible {
    background: var(--surface-hover);
  }
  .found span {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .dim {
    color: var(--dim);
  }
  .anon {
    margin-bottom: 10px;
  }
  .wait {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-top: 12px;
    padding: 8px 10px;
    background: var(--surface);
    border-radius: var(--r-control);
  }
  .step {
    margin-top: 12px;
    padding: 10px 12px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--r-inner-3);
  }
  .step-title {
    margin: 0;
    font-weight: 600;
  }
  .step .row {
    margin-top: 8px;
  }
  .grow {
    flex: 1;
  }
</style>
