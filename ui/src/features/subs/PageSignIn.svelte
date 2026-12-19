<!-- V116-SG14 The one Twitch sign-in Twitch's pages need in the app, asked here with the reason
     before the page opens, never as Twitch's login over it. After it, the same window goes on to
     the page. -->
<script lang="ts">
  import Button from '../../components/Button.svelte';
  import Dialog from '../../components/Dialog.svelte';
  import { pageGate } from './pageGate.svelte';
</script>

{#if pageGate.ask}
  <!-- V116-26 The same words and the same sign-in as Payments and subs on the account. -->
  <Dialog title="Unlock payments and subs" width={400} onclose={() => pageGate.close()}>
    <p class="lead">Payments and subs aren’t unlocked in the app yet.</p>
    <p class="hint">One Twitch sign-in in the app’s Twitch window. It stays signed in, then Twitch’s page opens.</p>
    {#if pageGate.note}<p class="err" role="status">{pageGate.note}</p>{/if}
    {#snippet footer()}
      <span class="grow"></span>
      <Button variant="ghost" onclick={() => pageGate.close()}>Not now</Button>
      <Button variant="primary" disabled={pageGate.busy} onclick={() => void pageGate.signIn()}>
        {pageGate.busy ? 'Waiting for Twitch…' : 'Unlock'}
      </Button>
    {/snippet}
  </Dialog>
{/if}

<style>
  .lead {
    margin: 0;
    font-weight: 600;
  }
  .hint {
    margin: 6px 0 0;
    color: var(--dim);
    font-size: 0.78rem;
  }
  .err {
    margin: 8px 0 0;
    color: var(--red);
    font-size: 0.85rem;
  }
  .grow {
    flex: 1;
  }
</style>
