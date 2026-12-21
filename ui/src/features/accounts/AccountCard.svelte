<!-- One account in the account manager (1.23): its two sign-ins, joined chats, default,
     remove, its Twitch profile (2.2). A missing sign-in is added to this same account (V102-19).
     V116-26 Three rows say what's unlocked and how: the Twitch account (added in the browser),
     Payments and subs (one Twitch sign-in in the app's Twitch window: Unlock), Extra Twitch features. -->
<script lang="ts">
  import Avatar from '../../components/Avatar.svelte';
  import Button from '../../components/Button.svelte';
  import GateFlag from '../../components/GateFlag.svelte';
  import Icon from '../../components/Icon.svelte';
  import { tooltip } from '../../components/tooltip.svelte';
  import { accountsIpc } from '../../ipc/accounts';
  import { cosmeticsIpc } from '../../ipc/cosmetics';
  import { formatNumber } from '../../lib/format';
  import { subsIpc } from '../../ipc/subs';
  import { payLine, payUnlocked } from './pay';
  import type { AccountView } from '../../ipc/bindings/AccountView';
  import type { TokenKind } from '../../ipc/bindings/TokenKind';
  import type { TokenView } from '../../ipc/bindings/TokenView';
  import { accounts } from '../../lib/accounts.svelte';
  import { gate } from '../../lib/gate.svelte';
  import { toast } from '../../lib/toast.svelte';
  import { alsoSevenTv } from './alsoSevenTv.svelte';
  import { tvSignIn } from './cyextvSignIn.svelte';
  import { cyextvIpc } from '../../ipc/cyextv';
  import SoonTag from '../../components/SoonTag.svelte';
  import { CYEXTV_READY } from '../../lib/cyextv';
  import GqlUnlock from './GqlUnlock.svelte';
  import SevenTvPaste from './SevenTvPaste.svelte';
  import ProfileEditor from './ProfileEditor.svelte';
  import ProfileImages from './ProfileImages.svelte';
  import { profileImagesIpc } from '../../ipc/profileImages';
  import { signIn } from './signIn.svelte';
  import { twitchPages } from './twitchPages.svelte';
  import { alsoPages } from './alsoPages.svelte';
  import { unlock } from '../unlock/unlock.svelte';
  import { accountName, missingScopesText, needsSignIn, tokenStatus } from './status';
  import { errorText } from '../../lib/errors';
  import { untrack } from 'svelte';
  import { cubicOut } from 'svelte/easing';
  import { slide } from 'svelte/transition';
  import { BASE, reduced } from '../../lib/motion';
  import { settingsPlace } from '../settings/place.svelte';
  import ConfirmButton from '../../components/ConfirmButton.svelte';

  let { account }: { account: AccountView } = $props();
  twitchPages.watch();

  const TOKENS: { kind: TokenKind; title: string; none: string; tip?: string }[] = [
    { kind: 'helix', title: 'Twitch account', tip: 'Sign in with Twitch, in your browser. Chat, follows, mod tools and blocked terms.', none: 'Not signed in. Chat, follows, mod tools and blocked terms.' },
    { kind: 'gql', title: 'Extra Twitch features', tip: 'The miner, following, channel points, GIFs, power-ups, votes, raids, badge picking and profile edits.', none: 'Not added. The miner, following, channel points, GIFs, power-ups, votes and raids.' },
  ];
  /** V116-26 Payments and subs: the Twitch sign-in and Twitch's login in the app window. */
  const pages = $derived(twitchPages.has(account.userId));
  const pay = $derived(payLine(account, pages));
  const payOpen = $derived(payUnlocked(account, pages));
  const paying = $derived(unlock.asked?.account === account.userId && unlock.asked.entry === 'twitch');

  const conn = $derived(accounts.connectionsOf(account.userId));
  const bothTokens = $derived(account.helix !== null && account.gql !== null);
  /** V102-19 The GQL options: asked for, or offered right after Sign in with Twitch. */
  let unlocking = $state(false);
  /** V108-7K The "Paste a 7TV token" steps. */
  let pasting = $state(false);
  const showUnlock = $derived(
    (unlocking || signIn.offer === account.userId) && (account.gql === null || needsSignIn(account.gql)),
  );

  // V107-Mo The profile editor stays open when you come back to Settings.
  let editing = $state(untrack(() => settingsPlace.open('accounts', `profile:${account.userId}`)));
  $effect(() => settingsPlace.setOpen('accounts', `profile:${account.userId}`, editing));
  /** V107-R19 Mocks test runs: the images work without a GQL sign-in. */
  let imagesMock = $state(false);
  profileImagesIpc.mocked().then((m) => (imagesMock = m)).catch(() => {});
  const canEdit = $derived(accounts.can('displayName', account.userId) || imagesMock);
  /** V106-31/32 7TV rejected the session or it ran out. */
  const ended = $derived(account.seventv.consent && !account.seventv.signedIn && account.seventv.expired);

  function tokenOf(kind: TokenKind): TokenView | null {
    return kind === 'helix' ? account.helix : account.gql;
  }

  async function attempt(action: () => Promise<void>) {
    try {
      await action();
    } catch (e) {
      toast.error(errorText(e));
    }
  }

  function removeAccount() {
    void attempt(() => accountsIpc.remove(account.userId));
  }

  // V1051-02 The same two clicks as removing the account.
  function withdraw() {
    void attempt(async () => {
      await cosmeticsIpc.withdraw(account.userId);
      toast.success(`7TV removed from ${account.displayName}.`);
    });
  }

  /** V116-26 The Twitch account signs in where "Open in" points (the browser by default); Extra
   * Twitch features show their two options (code or token). */
  function add(kind: TokenKind) {
    if (kind === 'helix') void signIn.start('helix', account.userId);
    else unlocking = true;
  }

  /** V116-26 Payments and subs: one Twitch sign-in in the app, then the extra features. */
  function unlockPay() {
    unlock.ask('twitch', account.userId);
  }

  /** V116-26 The prompt after Sign in with Twitch: the same Unlock. */
  function unlockPayFromPrompt() {
    const next = alsoPages.take();
    unlock.ask('twitch', account.userId, { after: () => next?.() });
  }

  function connectSevenTv() {
    const id = alsoSevenTv.take();
    if (id) unlock.ask('seventv', id, { shared: true });
  }

  function closeUnlock() {
    unlocking = false;
    if (signIn.offer === account.userId) signIn.offer = null;
  }
</script>

<section class="card" data-account={account.userId}>
  <header>
    <Avatar src={account.avatar} name={account.displayName} size={36} />
    <div class="who">
      <strong>{accountName(account)}</strong>
      {#if account.isDefault}<span class="default">Default</span>{/if}
    </div>
    {#if !account.isDefault}
      <Button small variant="ghost" onclick={() => attempt(() => accountsIpc.setDefault(account.userId))}>
        Make default
      </Button>
    {/if}
  </header>

  {#each TOKENS as t (t.kind)}
    {@const token = tokenOf(t.kind)}
    <div class="line" data-row={t.kind} class:lit={gate.lit?.userId === account.userId && gate.lit.kind === t.kind}>
      <span class="name" use:tooltip={{ label: t.title, hint: t.tip }}>{t.title}</span>
      {#if token}
        {@const status = tokenStatus(token)}
        <span class="status {status.tone}">{status.text}</span>
        <span class="acts">
          {#if needsSignIn(token)}
            <Button small disabled={signIn.kind !== null} onclick={() => add(t.kind)}>
              Sign in again
            </Button>
          {/if}
          {#if bothTokens}
            <Button small variant="ghost" onclick={() => attempt(() => accountsIpc.removeToken(account.userId, t.kind))}>
              Remove
            </Button>
          {/if}
        </span>
      {:else}
        <span class="status muted">{t.none}</span>
        <span class="acts">
          <Button small disabled={signIn.kind !== null || (t.kind === 'gql' && showUnlock)} onclick={() => add(t.kind)}>
            {t.kind === 'helix' ? 'Sign in' : 'Add'}
          </Button>
        </span>
      {/if}
    </div>
    {#if t.kind === 'gql' && showUnlock}<GqlUnlock {account} onclose={closeUnlock} />{/if}
    {#if t.kind === 'helix'}
      <!-- V116-26 -->
      <div class="line" data-row="pay">
        <span class="name" use:tooltip={{ label: 'Payments and subs', hint: 'Wallet, subscriptions, Bits, gifting and payment methods. Unlocked once with a Twitch sign-in in the app’s Twitch window.' }}>Payments and subs</span>
        <span class="status {pay.tone}">{pay.text}</span>
        <span class="acts">
          {#if payOpen}
            <Button
              small
              variant="ghost"
              onclick={() =>
                attempt(async () => {
                  await subsIpc.signOut(account.userId);
                  toast.success('Signed out of Twitch in the app.');
                })}
            >
              Sign out
            </Button>
          {:else}
            <Button small disabled={!!unlock.asked || signIn.kind !== null} onclick={unlockPay}>
              {paying ? 'Unlocking…' : 'Unlock'}
            </Button>
          {/if}
        </span>
      </div>
    {/if}
  {/each}

  <!-- V1051-02 -->
  <div class="line">
    <span class="name">7TV</span>
    <!-- V106-31/32 A rejected or run-out session reads "Sign-in ran out", not "Not signed in". -->
    <span class="status" class:muted={!account.seventv.consent} class:bad={ended}>
      {#if !account.seventv.consent}Not used{:else if account.seventv.signedIn}{account.seventv.until ? `Signed in until ${account.seventv.until}` : 'Signed in'}{:else if ended}Sign-in ran out{:else}Not signed in{/if}
    </span>
    <!-- V1051-02 A session only counts with consent; Sign out never shows beside "Not used". -->
    <span class="acts">
      {#if account.seventv.consent && account.seventv.signedIn}
        <Button small variant="ghost" onclick={() => attempt(() => cosmeticsIpc.signOut(account.userId))}>Sign out</Button>
      {:else}
        <Button small disabled={!!unlock.asked} onclick={() => unlock.ask('seventv', account.userId)}>
          {ended ? 'Sign in again' : 'Sign in'}
        </Button>
        <Button small variant="ghost" disabled={pasting} onclick={() => (pasting = true)}>Use your browser</Button>
      {/if}
      {#if account.seventv.consent}
        <ConfirmButton label="Withdraw" confirm="Click to withdraw" variant="ghost" onconfirm={withdraw} />
      {/if}
    </span>
  </div>

  <!-- V112-14 cyex.tv's own sign-in, in the browser. -->
  <div class="line" data-row="cyextv">
    <span class="name">cyex.tv</span>
    <!-- V112-23 Coming soon: shown, not usable. -->
    {#if !CYEXTV_READY}
      <span class="status"><SoonTag hint="cyex.tv isn’t open yet." /></span>
      <span class="acts"><Button small disabled>Sign in</Button></span>
    {:else}
    <span class="status" class:muted={!account.cyextv.signedIn && !account.cyextv.ended} class:bad={account.cyextv.ended}>
      {#if account.cyextv.signedIn}{account.cyextv.name ? `Signed in as ${account.cyextv.name}` : 'Signed in'}{:else if tvSignIn.waiting === account.userId}Finish in your browser{:else if account.cyextv.ended}Sign-in ran out{:else}Not signed in{/if}
    </span>
    <span class="acts">
    {#if account.cyextv.signedIn}
      <Button small variant="ghost" onclick={() => attempt(() => cyextvIpc.signOut(account.userId))}>Sign out</Button>
    {:else if tvSignIn.waiting === account.userId}
      <Button small variant="ghost" onclick={() => tvSignIn.cancel()}>Cancel</Button>
    {:else}
      <Button small onclick={() => void tvSignIn.start(account.userId)}>{account.cyextv.ended ? 'Sign in again' : 'Sign in'}</Button>
    {/if}
    </span>
    {/if}
  </div>

  {#if pasting && !(account.seventv.consent && account.seventv.signedIn)}<SevenTvPaste {account} onclose={() => (pasting = false)} />{/if}

  <!-- V116-SG14 V116-26 Asked once after Sign in with Twitch in the browser. -->
  {#if alsoPages.asking === account.userId}
    <div class="also" role="group" aria-label="Unlock payments and subs too?" transition:slide={{ duration: reduced() ? 0 : BASE, easing: cubicOut }}>
      <span><strong>Unlock payments and subs too?</strong> Wallet, subscriptions, Bits and gifting need one Twitch sign-in in the app.</span>
      <span class="acts">
        <Button small variant="primary" disabled={!!unlock.asked} onclick={unlockPayFromPrompt}>Unlock</Button>
        <Button small variant="ghost" onclick={() => alsoPages.later()}>Not now</Button>
      </span>
    </div>
  {/if}

  <!-- V108-7P -->
  {#if alsoSevenTv.asking === account.userId}
    <div class="also" role="group" aria-label="Also connect 7TV?" transition:slide={{ duration: reduced() ? 0 : BASE, easing: cubicOut }}>
      <span><strong>Also connect 7TV?</strong> Your paint and badge in chat.</span>
      <span class="acts">
        <Button small variant="primary" disabled={!!unlock.asked} onclick={connectSevenTv}>Connect</Button>
        <Button small variant="ghost" onclick={() => alsoSevenTv.later()}>Not now</Button>
      </span>
    </div>
  {/if}

  {#if account.helix && !needsSignIn(account.helix) && account.missingScopes.length}
    <p class="warn" use:tooltip={{ label: account.missingScopes.join(', ') }}>
      <Icon name="alert" size={14} />
      {missingScopesText(account.missingScopes.length)}
    </p>
  {/if}

  <div class="line">
    <span class="name">Joined chats</span>
    <span class="status">
      {#if conn?.joined}{formatNumber(conn.joined)}{:else}<span class="muted">None open</span>{/if}
      {#if conn?.refused.length}
        <span class="warn">· Twitch refused {conn.refused.map((l) => `#${l}`).join(', ')}</span>
      {/if}
    </span>
  </div>

  <!-- V107-H15 Opens and closes by height and opacity; reversing mid-way picks up where it is. -->
  {#if editing}
    <div class="editors" transition:slide={{ duration: reduced() ? 0 : BASE, easing: cubicOut }}>
      <ProfileEditor account={account.userId} /><ProfileImages account={account.userId} />
    </div>
  {/if}

  <footer>
    {#if canEdit}
      <Button small variant="ghost" icon="pencil" onclick={() => (editing = !editing)}>
        {editing ? 'Close profile' : 'Twitch profile'}
      </Button>
    {:else}
      <!-- V102-20 -->
      <span class="locked"><Button small variant="ghost" icon="pencil" disabled>Twitch profile</Button><GateFlag kind="gql" account={account.userId} /></span>
    {/if}
    <ConfirmButton label="Remove account" confirm="Click to remove" icon="trash" variant="ghost" onconfirm={removeAccount} />
  </footer>
</section>

<style>
  .card {
    margin-bottom: 12px;
    padding: 14px 16px 10px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--r-surface);
  }
  header {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-bottom: 8px;
  }
  .who {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .who strong {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .default {
    padding: 1px 6px;
    border-radius: var(--r-inner-3);
    background: var(--accent-dim);
    color: var(--accent-text);
    font-size: 0.72rem;
    font-weight: 700;
  }
  .also {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    margin: 2px 0 8px;
    padding: 8px 12px;
    background: var(--bg);
    border: 1px solid var(--accent-border);
    border-radius: var(--r-inner-3);
  }
  .also > span:first-child {
    flex: 1 1 220px;
    min-width: 0;
    color: var(--muted);
    font-size: 0.82rem;
  }
  .also strong {
    color: var(--text);
    font-size: 0.875rem;
    margin-right: 4px;
  }
  /* V116-26 A narrow card wraps: the buttons go under the status, never past the card's edge. */
  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 10px;
    min-height: 34px;
    padding: 3px 0;
    border-top: 1px solid var(--border);
    transition: background var(--fast);
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    margin-left: auto;
  }
  .line.lit {
    background: var(--accent-dim);
  }
  .name {
    flex: none;
    width: 140px;
    font-weight: 600;
  }
  .status {
    flex: 1 1 180px;
    min-width: 0;
    font-size: 0.85rem;
    overflow-wrap: anywhere;
  }
  .ok {
    color: var(--text);
  }
  .muted {
    color: var(--dim);
  }
  .warn {
    color: var(--yellow);
  }
  .bad {
    color: var(--red);
  }
  p.warn {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    padding: 8px 0;
    border-top: 1px solid var(--border);
    font-size: 0.82rem;
  }
  .locked {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  footer {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    justify-content: flex-end;
    padding-top: 8px;
    border-top: 1px solid var(--border);
  }
</style>
