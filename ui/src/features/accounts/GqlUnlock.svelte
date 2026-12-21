<!-- V102-19 Unlocks the GQL tools for an account signed in with Twitch: paste a GQL token
     (like Chatterino's advanced sign-in, but the name and user ID are the account's), or
     sign in with a code. Either way it has to be the same Twitch account. -->
<script lang="ts">
  import Button from '../../components/Button.svelte';
  import { accountsIpc } from '../../ipc/accounts';
  import type { AccountView } from '../../ipc/bindings/AccountView';
  import { toast } from '../../lib/toast.svelte';
  import { alsoSevenTv } from './alsoSevenTv.svelte';
  import { signIn } from './signIn.svelte';
  import { twitchPages } from './twitchPages.svelte';
  import { errorText } from '../../lib/errors';

  let { account, onclose }: { account: AccountView; onclose?: () => void } = $props();

  let token = $state('');
  let busy = $state(false);

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    busy = true;
    const before = alsoSevenTv.snapshot(twitchPages.connected);
    try {
      await accountsIpc.addGqlToken(account.userId, token);
      alsoSevenTv.added('gql', account.userId, before);
      token = '';
      toast.success('Extra Twitch features unlocked.');
      onclose?.();
    } catch (err) {
      toast.error(errorText(err));
    } finally {
      busy = false;
    }
  }
</script>

<div class="unlock">
  <div class="head">
    <strong>Add Extra Twitch features</strong>
    <span>The miner, following, channel points, GIFs and power-ups.</span>
  </div>
  <!-- V116-27 One grid: both buttons share a column (one right edge, one width), the field is a
       button's height. -->
  <form class="ways" onsubmit={submit}>
    <span>Approve a code on Twitch as {account.displayName}.</span>
    <Button small disabled={signIn.kind !== null} onclick={() => signIn.start('gql', account.userId)}>Get a code</Button>
    <input
      class="field mono"
      type="password"
      placeholder="Or paste a token"
      aria-label="Token for Extra Twitch features"
      autocomplete="off"
      spellcheck="false"
      bind:value={token}
    />
    <Button type="submit" small disabled={!token.trim() || busy}>{busy ? 'Checking…' : 'Add token'}</Button>
  </form>
  {#if onclose}
    <div class="end"><Button small variant="ghost" onclick={onclose}>Not now</Button></div>
  {/if}
</div>

<style>
  .unlock {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 4px 0 8px;
    padding: 10px 12px;
    background: var(--bg);
    border: 1px solid var(--accent-border);
    border-radius: var(--r-surface);
  }
  .head {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .head span,
  .ways span {
    color: var(--muted);
    font-size: 0.82rem;
  }
  .ways {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
    gap: 8px;
  }
  .ways > :global(button) {
    justify-self: stretch;
  }
  .ways input {
    min-width: 0;
    height: 27px;
  }
  .mono {
    font-family: var(--font-mono);
  }
  .end {
    display: flex;
    justify-content: flex-end;
  }
</style>
