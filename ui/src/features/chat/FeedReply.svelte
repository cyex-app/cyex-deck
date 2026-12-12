<!-- V114-30 A reply written under a feed line (Mentions, custom feeds): it goes into the
     line's own chat as the account that has that chat. Enter sends, Escape closes. -->
<script lang="ts">
  import { onMount } from 'svelte';

  import Button from '../../components/Button.svelte';
  import { chatxIpc } from '../../ipc/chatx';
  import { accounts } from '../../lib/accounts.svelte';
  import { errorText } from '../../lib/errors';
  import { enterKey } from '../../lib/keys';
  import { toast } from '../../lib/toast.svelte';

  let {
    channel,
    id,
    to,
    account,
    ondone,
  }: {
    channel: string;
    /** The line being replied to. */
    id: string;
    /** Whose line it is. */
    to: string;
    /** The user id the reply goes out as. */
    account: string;
    ondone: () => void;
  } = $props();

  let text = $state('');
  let busy = $state(false);
  let field = $state<HTMLInputElement>();
  const as = $derived(accounts.list.find((a) => a.userId === account)?.displayName ?? '');

  onMount(() => field?.focus());

  async function send() {
    const t = text.trim();
    if (!t || busy) return;
    busy = true;
    try {
      await chatxIpc.feedReply(channel, id, account, t);
      ondone();
    } catch (e) {
      toast.error(errorText(e));
    } finally {
      busy = false;
    }
  }
</script>

<div class="reply">
  <input
    bind:this={field}
    bind:value={text}
    maxlength="500"
    placeholder="Reply to {to}{as ? ` as ${as}` : ''}"
    aria-label="Reply to {to} in {channel}"
    onclick={(e) => e.stopPropagation()}
    onkeydown={(e) => {
      if (e.key === 'Escape') {
        e.stopPropagation();
        ondone();
      } else if (enterKey(e)) {
        e.preventDefault();
        void send();
      }
    }}
  />
  <Button small variant="primary" disabled={!text.trim() || busy} onclick={send}>Send</Button>
  <Button small variant="ghost" onclick={ondone}>Cancel</Button>
</div>

<style>
  .reply {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 2px 10px 6px;
  }
  input {
    flex: 1;
    min-width: 0;
  }
</style>
