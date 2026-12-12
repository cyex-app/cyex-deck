<!-- V114-12 The mods in the chat right now (Twitch's chatters list by role), A-Z; a name
     opens their usercard. Read when it opens, every 2 minutes while it shows, and by hand. -->
<script lang="ts">
  import Button from '../../components/Button.svelte';
  import EmptyState from '../../components/EmptyState.svelte';
  import IconButton from '../../components/IconButton.svelte';
  import Card from '../../components/PanelCard.svelte';
  import UserLink from '../../components/UserLink.svelte';
  import { modIpc } from '../../ipc/moderation';
  import { everyShown } from '../../lib/awake';
  import { errorText } from '../../lib/errors';
  import { formatNumber } from '../../lib/format';
  import { latest } from '../../lib/latest';

  let { login }: { login: string } = $props();

  const EVERY_MS = 120_000;

  let mods = $state<string[] | null>(null);
  let loading = $state(false);
  let problem = $state('');

  const seq = latest();
  function load() {
    const ok = seq.begin();
    loading = true;
    modIpc
      .activeMods(login)
      .then((m) => {
        if (!ok()) return;
        mods = m;
        problem = '';
      })
      .catch((e) => ok() && (problem = errorText(e)))
      .finally(() => ok() && (loading = false));
  }

  $effect(() => {
    load();
    return everyShown(load, EVERY_MS);
  });
</script>

<Card title={mods?.length ? `Mods in chat · ${formatNumber(mods.length)}` : 'Mods in chat'} flush>
  {#snippet tools()}
    <IconButton icon="refresh" label="Refresh" size={14} disabled={loading} onclick={load} />
  {/snippet}
  {#if problem}
    <p class="empty">{problem} <Button small variant="link" onclick={load}>Retry</Button></p>
  {:else if mods === null}
    <p class="empty">Loading…</p>
  {:else if !mods.length}
    <EmptyState icon="sword" text="No mods in chat." />
  {:else}
    <ul>
      {#each mods as m (m)}
        <li><UserLink channel={login} login={m}>{m}</UserLink></li>
      {/each}
    </ul>
  {/if}
</Card>

<style>
  ul {
    margin: 0;
    padding: 4px 0;
    list-style: none;
  }
  li {
    display: flex;
    align-items: center;
    min-height: 28px;
    padding: 0 10px;
    overflow: hidden;
    font-size: 0.82rem;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  li:hover {
    background: var(--surface-hover);
  }
  .empty {
    margin: 0;
    padding: 10px;
    color: var(--muted);
    font-size: 0.8rem;
  }
</style>
