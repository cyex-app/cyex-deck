<!-- V116-SG14 The one Twitch sign-in Twitch's pages need in the app, asked here with the reason
     before the page opens, never as Twitch's login over it. After it, the same window goes on to
     the page. -->
<script lang="ts">
  import Button from '../../components/Button.svelte';
  import Dialog from '../../components/Dialog.svelte';
  import { pageGate } from './pageGate.svelte';
</script>

{#if pageGate.ask}
  <Dialog title="Sign in to Twitch" width={400} onclose={() => pageGate.close()}>
    <p class="lead">Sign in to Twitch once to pay and manage subs here.</p>
    <p class="hint">Twitch’s login opens in its own window. It stays signed in after.</p>
    {#if pageGate.note}<p class="err" role="status">{pageGate.note}</p>{/if}
    {#snippet footer()}
      <span class="grow"></span>
      <Button variant="ghost" onclick={() => pageGate.close()}>Not now</Button>
      <Button variant="primary" disabled={pageGate.busy} onclick={() => void pageGate.signIn()}>
        {pageGate.busy ? 'Waiting for Twitch…' : 'Sign in'}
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
