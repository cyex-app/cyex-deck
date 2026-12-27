<!-- P8 A VOD's chat in step with the video. Twitch hands out about 50 lines from a point
     in time, so they're fetched a little ahead as the video plays, and again after a seek.
     V117-05 It sits in the chat's place, so it folds away and back like the chat; folded, it
     stops where it is and fetches nothing until it shows again. -->
<script lang="ts">
  import { onDestroy, tick, type Snippet } from 'svelte';

  import type { ChatMessage } from '../../ipc/bindings/ChatMessage';
  import { playerIpc } from '../../ipc/player';
  import { stopScroll } from '../../lib/smoothScroll';
  import { catalogs } from './catalog.svelte';
  import { lineClick } from './clicks';
  import Line from './Line.svelte';
  import { replayFetch } from './replayFetch';
  import Loading from '../../components/Loading.svelte';

  interface Props {
    videoId: string;
    /** Where the video is, in seconds. */
    time: number;
    login: string;
    name: string;
    onlive: () => void;
    actions?: Snippet;
    onheaderdown?: (e: PointerEvent) => void;
    /** V117-05 Folded away (kept out of sight): no fetches, the lines stay as they are. */
    paused?: boolean;
  }

  let { videoId, time, login, name, onlive, actions, onheaderdown, paused = false }: Props = $props();

  /** V117-05 The video's time while shown; held where it was while folded away. */
  let held = 0;
  const now = $derived.by(() => {
    if (!paused) held = time;
    return held;
  });

  // svelte-ignore state_referenced_locally
  onDestroy(catalogs.loadChannel(login));
  void catalogs.loadGlobal();

  interface Item {
    m: ChatMessage;
    at: number;
  }

  let items = $state.raw<Item[]>([]);
  let from = 0;
  /** Up to where lines are loaded, in seconds. */
  let to = -1;
  let loading = $state(false);
  /** The first answer is in; before it the list says it's loading, not empty. */
  let loaded = $state(false);
  let list = $state<HTMLElement>();
  let following = $state(true);

  async function load(offset: number, fresh: boolean) {
    loading = true;
    const at = Math.max(0, Math.floor(offset));
    try {
      const got = (await playerIpc.comments(videoId, at)).map((m) => ({ m, at: Number(m.id.split('@')[0]) }));
      if (fresh) {
        items = got;
        from = at;
        following = true;
      } else {
        const seen = new Set(items.map((i) => i.m.id));
        items = [...items, ...got.filter((i) => !seen.has(i.m.id))].slice(-600);
      }
      const newest = got.length ? got[got.length - 1].at : at + 30;
      // A second packed with lines: move on rather than ask for it again.
      to = Math.max(newest, at + 1);
    } catch {
      to = at + 30;
    } finally {
      loading = false;
      loaded = true;
    }
  }

  $effect(() => {
    const t = now;
    const step = replayFetch({ t, from, to, loading, paused });
    if (step === 'fresh') void load(t, true);
    else if (step === 'more') void load(to, false);
  });

  const shown = $derived(items.filter((i) => i.at <= now).slice(-150));

  $effect(() => {
    void shown;
    if (following) void tick().then(toBottom);
  });

  function toBottom() {
    if (!list) return;
    stopScroll(list);
    list.scrollTop = list.scrollHeight;
  }

  /** Where the list was at the last scroll event. */
  let lastTop = 0;

  // V103-11 The wheel up leaves the bottom right away and following starts again only on
  // the way down: a smooth scroll up spends its first frames near the bottom.
  function onscroll() {
    if (!list) return;
    const near = list.scrollTop + list.clientHeight >= list.scrollHeight - 24;
    const down = list.scrollTop >= lastTop;
    lastTop = list.scrollTop;
    if (!near) following = false;
    else if (down || list.scrollHeight <= list.clientHeight) following = true;
  }

  function onwheel(e: WheelEvent) {
    if (e.deltaY < 0 && list && list.scrollHeight > list.clientHeight) following = false;
  }
</script>

<section class="replay">
  <!-- The header drags a tile in a tiled tab (U3); its buttons stay clickable. -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <header data-tile-head onpointerdown={onheaderdown}>
    <span class="title">{name}</span>
    <span class="tag">Chat replay</span>
    <button class="switch" onclick={onlive}>Live chat</button>
    {@render actions?.()}
  </header>
  <!-- V110-F83 Names open the usercard, links go through the app. -->
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="list" bind:this={list} {onscroll} {onwheel} onclick={lineClick}>
    {#each shown as i (i.m.id)}
      <div data-channel={login}><Line m={i.m} channel={login} /></div>
    {:else}
      {#if loading || !loaded}<Loading label="Loading chat…" />{:else}<p class="empty">No chat here yet.</p>{/if}
    {/each}
  </div>
</section>

<style>
  .replay {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--page);
  }
  header {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 36px;
    padding: 0 6px 0 12px;
    border-bottom: 1px solid var(--border);
  }
  header :global(.icon-btn) {
    width: 28px;
    height: 28px;
  }
  .title {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 700;
  }
  .tag {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--dim);
    font-size: 0.75rem;
  }
  /* V117-30 28 px, as every button in the row (the account and Follow buttons). */
  .switch {
    flex: none;
    display: inline-flex;
    align-items: center;
    height: 28px;
    white-space: nowrap;
    padding: 0 10px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--r-control);
    color: var(--muted);
    font-size: 0.75rem;
    font-weight: 600;
  }
  .switch:hover {
    color: var(--text);
  }
  .list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 4px 0;
    font-family: var(--chat-font);
    font-size: var(--chat-size);
  }
  .empty {
    margin: 16px;
    color: var(--dim);
    text-align: center;
  }
</style>
