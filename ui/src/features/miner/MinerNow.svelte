<!-- V116-08 What gets watch time now and why: the rule that picked each slot (from Rust's
     pick), and streams playing here (W1). Comes with the paced status; nothing polls. -->
<script lang="ts">
  import Avatar from '../../components/Avatar.svelte';
  import type { MinedChannel } from '../../ipc/bindings/MinedChannel';
  import { whoText } from '../../lib/who.svelte';
  import { miner } from './miner.svelte';
  import { whyText } from './watchRules';

  const st = $derived(miner.status);
  const byId = $derived(new Map((st?.channels ?? []).map((c) => [c.id, c])));
  interface Item {
    id: string;
    c: MinedChannel | undefined;
    why: string;
  }
  const items = $derived.by((): Item[] => {
    if (!st) return [];
    const out: Item[] = (st.why ?? []).map((w) => ({ id: w.id, c: byId.get(w.id), why: w.badge ? 'Earning a badge' : whyText(w) }));
    for (const c of st.channels) if (c.watching && !out.some((o) => o.id === c.id)) out.push({ id: c.id, c, why: 'Playing here' });
    return out;
  });
  const empty = $derived(!st?.running ? 'The miner is off.' : st.channels.some((c) => c.live) ? 'Starting…' : 'Nothing live to mine.');
</script>

<section class="panel" aria-labelledby="miner-now-h">
  <header><h2 id="miner-now-h">Watching now</h2></header>
  <div class="body">
    {#if items.length}
      <ul>
        {#each items as it (it.id)}
          <li>
            <Avatar src={it.c?.avatar ?? null} name={it.c?.name ?? ''} size={24} />
            <span class="text">
              <span class="name">{it.c ? whoText(it.c.login, it.c.name) : '…'}</span>
              <span class="why">{it.why}</span>
            </span>
          </li>
        {/each}
      </ul>
    {:else}
      <p class="empty">{empty}</p>
    {/if}
  </div>
</section>

<style>
  .panel {
    container-type: inline-size;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--r-surface);
  }
  header {
    display: flex;
    align-items: center;
    height: 34px;
    padding: 0 10px;
    border-bottom: 1px solid var(--border);
  }
  h2 {
    margin: 0;
    font-size: 0.8rem;
    font-weight: 700;
  }
  .body {
    padding: 10px;
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .name {
    overflow: hidden;
    font-size: 0.85rem;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .why,
  .empty {
    margin: 0;
    color: var(--dim);
    font-size: var(--text-hint);
  }
</style>
