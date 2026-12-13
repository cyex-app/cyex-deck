<!-- V114-10 Who is monitored or restricted in the channel, newest first, each with Remove.
     Twitch has no list to read, so it starts empty and fills live: other mods' changes
     (`channel.suspicious_user.update`), their messages and your own changes (V114-09's
     record, `low_trust`). -->
<script lang="ts">
  import Button from '../../components/Button.svelte';
  import EmptyState from '../../components/EmptyState.svelte';
  import Card from '../../components/PanelCard.svelte';
  import UserLink from '../../components/UserLink.svelte';
  import type { LowTrustEntry } from '../../ipc/bindings/LowTrustEntry';
  import { modIpc } from '../../ipc/moderation';
  import { errorText } from '../../lib/errors';
  import { ago } from '../../lib/format';
  import { toast } from '../../lib/toast.svelte';
  import { whoName } from '../../lib/who.svelte';

  let { account, login, list }: { account: string; login: string; list: LowTrustEntry[] } = $props();

  let busy = $state<Record<string, boolean>>({});

  async function remove(w: LowTrustEntry) {
    if (busy[w.userId]) return;
    busy[w.userId] = true;
    try {
      await modIpc.run(account, login, w.restricted ? 'unrestrict' : 'unmonitor', w.login);
    } catch (e) {
      toast.error(errorText(e));
    } finally {
      busy[w.userId] = false;
    }
  }
</script>

<Card title="Suspicious users" flush>
  {#if !list.length}
    <EmptyState icon="eye" text="Nobody yet. Twitch doesn’t share the list, so it fills as people are monitored or restricted." />
  {:else}
    <ul>
      {#each list as w (w.userId)}
        <li>
          <span class="name"><UserLink channel={login} login={w.login}>{whoName(w.login, w.display)}</UserLink></span>
          <span class="meta">{w.restricted ? 'Restricted' : 'Monitored'} · {ago(w.ts)}</span>
          <Button small variant="ghost" disabled={busy[w.userId]} onclick={() => void remove(w)}>Remove</Button>
        </li>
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
    gap: 8px;
    min-height: 32px;
    padding: 0 6px 0 10px;
  }
  li:hover {
    background: var(--surface-hover);
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    font-size: 0.82rem;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .meta {
    flex: none;
    color: var(--muted);
    font-size: 0.72rem;
    font-variant-numeric: tabular-nums;
  }
</style>
