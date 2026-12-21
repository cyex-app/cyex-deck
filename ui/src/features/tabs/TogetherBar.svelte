<!-- V113-15 Stream Together in the chat of a watched stream: "Streaming together with A and B"
     and "Watch all", which opens the picker. Closed, it stays away until the session or who's in
     it changes. Only the first live stream tile in a tab with its chat shown carries it, so a tab
     shows one at most, and never a chat-only tab. When a session the user added streams from
     ends: "Close their streams", once. -->
<script lang="ts">
  import Button from '../../components/Button.svelte';
  import IconButton from '../../components/IconButton.svelte';
  import { tooltip } from '../../components/tooltip.svelte';
  import { settings } from '../../lib/settings.svelte';
  import { listNames } from '../chat/sharedChat';
  import { tabs } from './tabs.svelte';
  import { barShows } from './together.ts';
  import { together } from './together.svelte';
  import { whoName } from '../../lib/who.svelte';

  interface Props {
    /** The tile this chat sits in. */
    tile: string;
    /** The chat's channel login. */
    login: string;
  }

  let { tile, login }: Props = $props();

  $effect(() => together.watch(login));

  const tab = $derived(tabs.tabOf(tile));
  const o = $derived(settings.v.appearance.offerTogether ? together.offerIn(tab) : null);
  const shows = $derived(
    !!o && o.host.id === tile && barShows(o.offer, together.uncheckedIn(o.session), together.dismissed[o.tab.id], o.key),
  );
  const closing = $derived(tab && together.closing[tab.id]?.host === login ? together.closing[tab.id] : null);
  const names = $derived(o ? listNames(o.offer.map((p) => whoName(p.login, p.name))) : '');
</script>

{#if shows && o}
  <div class="together" role="status">
    <span class="text" use:tooltip={`Streaming together with ${names}`}>Streaming together with <b>{names}</b></span>
    <Button small variant="primary" onclick={() => together.open(o)}>Watch all</Button>
    <IconButton icon="x" label="Not now" size={14} onclick={() => together.dismiss(o.tab.id, o.key)} />
  </div>
{:else if closing && tab}
  <div class="together" role="status">
    <span class="text">Stream Together ended</span>
    <Button small onclick={() => together.closeTheirs(tab.id)}>Close their streams</Button>
    <IconButton icon="x" label="Keep them" size={14} onclick={() => together.forgetClosing(tab.id)} />
  </div>
{/if}

<style>
  .together {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 8px;
    margin: 6px 8px 2px;
    padding: 4px 4px 4px 10px;
    background: var(--surface);
    border: 1px solid var(--border-strong);
    border-radius: var(--r-surface);
    font-size: 0.8rem;
    color: var(--muted);
  }
  /* A narrow chat puts the buttons under the text instead of cutting it to a letter. */
  .text {
    flex: 1 1 150px;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  b {
    color: var(--text);
    font-weight: 600;
  }
</style>
