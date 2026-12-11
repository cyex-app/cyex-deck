<!-- V114-15 Try a message on AutoMod: type it, press Check, and Twitch says whether AutoMod
     would hold it with this channel's levels. Nothing goes to chat. Helix, the broadcaster's
     own sign-in with `moderation:read`. -->
<script lang="ts">
  import Button from '../../components/Button.svelte';
  import NeedsSignIn from '../../components/NeedsSignIn.svelte';
  import { modsetIpc } from '../../ipc/modset';
  import { accounts } from '../../lib/accounts.svelte';
  import { errorText } from '../../lib/errors';
  import { latest } from '../../lib/latest';
  import { MAX_TEST_CHARS, testable, verdictText } from './automodTest';
  import { useOwner } from './owner';

  const READ = 'moderation:read';
  const owner = useOwner();
  const id = $derived(owner.account ?? owner.who?.accountId ?? null);
  const me = $derived(accounts.list.find((a) => a.userId === id));
  const can = $derived(Boolean(me?.helix) && !me?.missingScopes.includes(READ));

  let text = $state('');
  let busy = $state(false);
  let verdict = $state<boolean | null>(null);
  let problem = $state('');
  const guard = latest();

  async function check() {
    if (busy || !testable(text)) return;
    const ok = guard.begin();
    busy = true;
    problem = '';
    try {
      const permitted = await modsetIpc.automodCheck(text.trim(), owner.account);
      if (ok()) verdict = permitted;
    } catch (e) {
      if (ok()) {
        verdict = null;
        problem = errorText(e);
      }
    } finally {
      if (ok()) busy = false;
    }
  }

  /** A new text makes the last answer stale. */
  function edited() {
    guard.cancel();
    busy = false;
    verdict = null;
    problem = '';
  }
</script>

<div class="test">
  <h5>Try a message</h5>
  {#if !can}
    <p class="hint"><NeedsSignIn kind="helix" account={id} text="The AutoMod test needs it." /></p>
  {:else}
    <form
      class="add"
      onsubmit={(e) => {
        e.preventDefault();
        void check();
      }}
    >
      <input class="field" placeholder="A message to test" aria-label="A message to test" maxlength={MAX_TEST_CHARS} bind:value={text} oninput={edited} />
      <Button small type="submit" disabled={busy || !testable(text)}>Check</Button>
    </form>
    <p class="hint" role="status" aria-live="polite">
      {#if problem}<span class="bad">{problem}</span>{:else if verdict !== null}<span class:held={!verdict}>{verdictText(verdict)}</span>{:else}Asks Twitch with your levels. Nothing goes to chat.{/if}
    </p>
  {/if}
</div>

<style>
  .test {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-top: 4px;
  }
  h5 {
    margin: 0;
    color: var(--muted);
    font-size: 0.78rem;
    font-weight: 600;
  }
  .add {
    display: flex;
    gap: 6px;
  }
  .add .field {
    flex: 1;
    min-width: 0;
  }
  .hint {
    margin: 0;
    color: var(--muted);
    font-size: 0.78rem;
  }
  .held,
  .bad {
    color: var(--red);
  }
  .hint span:not(.held):not(.bad) {
    color: var(--green);
  }
</style>
