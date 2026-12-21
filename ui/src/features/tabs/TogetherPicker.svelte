<!-- V113-15 Which Stream Together partners to add to the tab: one row each with picture, name and
     live or offline. Live ones start ticked, offline ones unticked and greyed, and ones left out
     earlier in the same session stay unticked. Added as video only; the shared chat already
     carries their lines. -->
<script lang="ts">
  import Avatar from '../../components/Avatar.svelte';
  import Button from '../../components/Button.svelte';
  import Dialog from '../../components/Dialog.svelte';
  import Icon from '../../components/Icon.svelte';
  import { addLabel, initialTicks, room } from './together.ts';
  import { together } from './together.svelte';
  import { tabs, tiles } from './tabs.svelte';
  import { whoName } from '../../lib/who.svelte';

  const at = together.picker;
  const tab = $derived(at ? tabs.tab(at.tab) : undefined);
  const o = $derived(together.offerIn(tab));
  const space = $derived(tab ? room(tiles(tab)) : 0);

  /** Ticks the user changed; the rest follow `initialTicks`, which fills in as live states load. */
  let touched = $state<Record<string, boolean>>({});
  const first = $derived(o ? initialTicks(o.offer, (id) => together.live(id), together.uncheckedIn(o.session)) : new Set<string>());
  const ticked = $derived(new Set((o?.offer ?? []).filter((p) => touched[p.id] ?? first.has(p.id)).map((p) => p.id)));
  const over = $derived(ticked.size > space);

  const close = () => (together.picker = null);

  async function add() {
    if (!o || !ticked.size || over) return;
    close();
    await together.add(o, ticked);
  }
</script>

<Dialog title="Watch together" width={360} onclose={close} onsubmit={add}>
  {#if o}
    <p class="lead">Their chats are already in this one. Streams only, in this tab.</p>
    <div class="list" role="group" aria-label="Streams to add">
      {#each o.offer as p (p.id)}
        {@const live = together.live(p.id)}
        {@const card = together.cards[p.id]}
        <label class="row" class:off={live === false}>
          <input type="checkbox" checked={ticked.has(p.id)} onchange={(e) => (touched = { ...touched, [p.id]: e.currentTarget.checked })} />
          <span class="box">{#if ticked.has(p.id)}<Icon name="check" size={12} />{/if}</span>
          <Avatar src={card?.avatar} name={p.name} size={22} />
          <span class="name">{whoName(p.login, p.name)}</span>
          {#if live === true}<span class="state live">Live</span>{:else if live === false}<span class="state">Offline</span>{/if}
        </label>
      {/each}
    </div>
    {#if over}<p class="note">A tab holds 9 streams. Room for {space} more.</p>{/if}
  {:else}
    <p class="lead">Nobody left to add.</p>
  {/if}
  {#snippet footer()}
    <Button variant="ghost" onclick={close}>Cancel</Button>
    {#if o}<Button variant="primary" disabled={!ticked.size || over} onclick={add}>{addLabel(ticked.size)}</Button>{/if}
  {/snippet}
</Dialog>

<style>
  .lead {
    margin: 0 0 10px;
    color: var(--muted);
    font-size: var(--text-sub);
  }
  .note {
    margin: 8px 0 0;
    color: var(--muted);
    font-size: var(--text-hint);
  }
  .list {
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-height: 320px;
    overflow-y: auto;
  }
  .row {
    position: relative;
    display: flex;
    align-items: center;
    gap: 9px;
    min-height: 34px;
    padding: 0 8px;
    border-radius: var(--r-inner-3);
    cursor: pointer;
  }
  .row:hover {
    background: var(--row-hover);
  }
  .row.off .name,
  .row.off :global(.avatar) {
    opacity: 0.5;
  }
  input {
    position: absolute;
    opacity: 0;
    pointer-events: none;
  }
  .box {
    display: grid;
    flex: none;
    place-items: center;
    width: 16px;
    height: 16px;
    border: 1px solid var(--border-strong);
    border-radius: var(--r-inner-3);
    background: var(--surface);
    color: var(--accent-ink);
  }
  input:checked + .box {
    background: var(--accent);
    border-color: var(--accent-line);
  }
  input:focus-visible + .box {
    outline: 2px solid var(--focus-ring);
    outline-offset: 2px;
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .state {
    flex: none;
    color: var(--dim);
    font-size: var(--text-hint);
  }
  .state.live {
    color: var(--text);
  }
  .state.live::before {
    content: '';
    display: inline-block;
    width: 6px;
    height: 6px;
    margin-right: 5px;
    border-radius: 50%;
    background: var(--live);
    vertical-align: 1px;
  }
</style>
