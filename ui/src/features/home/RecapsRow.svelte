<!-- V114-26 Stream Recaps: the highlight reel of the last stream of channels you follow, a row
     of small tiles on Home. A tile plays the reel in the story player. Shown only when some
     channel has one; without the GQL sign-in stories need, or when Twitch fails, it stays out
     of the way. -->
<script lang="ts">
  import { untrack } from 'svelte';
  import { imgDecoding } from '../../lib/platform';

  import Avatar from '../../components/Avatar.svelte';
  import type { ChannelCard } from '../../ipc/bindings/ChannelCard';
  import type { Recap } from '../../ipc/bindings/Recap';
  import { recapsIpc } from '../../ipc/browse';
  import { formatDate } from '../../lib/format';
  import StoryViewer from '../player/StoryViewer.svelte';
  import { recapCandidates } from './recaps';
  import { whoName, whoText } from '../../lib/who.svelte';

  interface Props {
    follows: readonly ChannelCard[] | null;
    account: string | null;
  }

  let { follows, account }: Props = $props();

  let recaps = $state.raw<Recap[]>([]);
  let playing = $state<ChannelCard | null>(null);

  // Asked again when the account or the set of recent channels changes, not on every poll.
  const asked = $derived(follows && account ? recapCandidates(follows, Date.now()).join() : '');

  $effect(() => {
    const key = asked;
    const who = account;
    if (!key || !who) {
      recaps = [];
      return;
    }
    let alive = true;
    untrack(() => {
      recapsIpc
        .followed(who, key.split(','))
        .then((list) => alive && (recaps = list))
        .catch(() => alive && (recaps = []));
    });
    return () => (alive = false);
  });

  const byId = $derived(new Map((follows ?? []).map((c) => [c.id, c])));
  const tiles = $derived(recaps.flatMap((r) => (byId.has(r.channelId) ? [{ r, c: byId.get(r.channelId)! }] : [])));
</script>

{#if tiles.length}
  <section>
    <h2>Recaps <span class="count">{tiles.length}</span></h2>
    <div class="row">
      {#each tiles as { r, c } (c.id)}
        <button class="tile" onclick={() => (playing = c)} aria-label="{whoText(c.login, c.name)}, recap of {formatDate(new Date(r.createdAt))}">
          <span class="pic">
            {#if r.image}<img src={r.image} alt="" loading="lazy" decoding={imgDecoding()} />{/if}
            <span class="who"><Avatar src={c.avatar} name={c.name} size={20} /></span>
          </span>
          <span class="name" title={whoText(c.login, c.name)}>{whoName(c.login, c.name)}</span>
          <span class="date">{formatDate(new Date(r.createdAt))}</span>
        </button>
      {/each}
    </div>
  </section>
{/if}
{#if playing && account}
  <StoryViewer channelId={playing.id} {account} name={whoName(playing.login, playing.name)} avatar={playing.avatar} recaps onclose={() => (playing = null)} />
{/if}

<style>
  section {
    margin-top: 14px;
  }
  h2 {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0 0 10px;
    font-size: 0.85rem;
    font-weight: 600;
  }
  .count {
    color: var(--dim);
    font-weight: 400;
  }
  .row {
    display: flex;
    gap: 10px;
    padding-bottom: 6px;
    overflow-x: auto;
  }
  .tile {
    flex: none;
    display: flex;
    flex-direction: column;
    gap: 3px;
    width: 92px;
    padding: 0;
    background: none;
    border: 0;
    color: var(--text);
    text-align: left;
  }
  .pic {
    position: relative;
    aspect-ratio: 9 / 14;
    background: var(--surface);
    border-radius: var(--r-inner-3);
    overflow: hidden;
  }
  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    transition: transform var(--base) var(--ease);
  }
  .tile:hover img {
    transform: scale(1.04);
  }
  .who {
    position: absolute;
    left: 5px;
    bottom: 5px;
    display: flex;
    background: var(--scrim-strong);
    border-radius: 50%;
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 0.78rem;
    font-weight: 600;
  }
  .date {
    color: var(--dim);
    font-size: 0.72rem;
  }
</style>
