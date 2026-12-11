<!-- V114-07 The one way to turn Shield Mode on: a confirm box, Cancel focused, so a stray
     Enter or click can't ruin a moment. A held Enter from before it opened doesn't count. -->
<script lang="ts">
  import Button from '../../components/Button.svelte';
  import Dialog from '../../components/Dialog.svelte';

  let { onyes, onno }: { onyes: () => void; onno: () => void } = $props();
</script>

<Dialog title="Turn on Shield Mode?" onclose={onno} width={360}>
  <p>Chat switches to your Shield Mode settings right away. You can turn it off any time.</p>
  {#snippet footer()}
    <span data-autofocus><Button variant="ghost" onclick={onno}>Cancel</Button></span>
    <Button variant="primary" onclick={onyes}>Turn on</Button>
  {/snippet}
</Dialog>

<style>
  p {
    margin: 0;
    color: var(--muted);
    font-size: var(--text-sub);
  }
</style>
