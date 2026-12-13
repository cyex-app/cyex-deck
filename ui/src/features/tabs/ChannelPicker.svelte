<!-- 1.14 Channel field: a name, user id or twitch.tv link, searched as you type. Suggestions come
     from Twitch's search plus the exact match (offline too), best match first (`matchChannels`).
     Nothing is picked until one result is left or you choose; Enter takes the first and adds it, arrows move. -->
<script lang="ts">
  import { enterKey } from '../../lib/keys';
  import { untrack } from 'svelte';

  import Avatar from '../../components/Avatar.svelte';
  import Icon from '../../components/Icon.svelte';
  import Loading from '../../components/Loading.svelte';
  import type { ChannelInfo } from '../../ipc/bindings/ChannelInfo';
  import type { ChannelCard } from '../../ipc/bindings/ChannelCard';
  import { discoverIpc } from '../../ipc/browse';
  import { channelIpc } from '../../ipc/player';
  import { tabsIpc } from '../../ipc/tabs';
  import { formatNumber } from '../../lib/format';
  import { errorText } from '../../lib/errors';
  import ChannelPreview from './ChannelPreview.svelte';
  import { FollowerCounts, followersText } from './channelFollowers';
  import { rowFollowers, showsPreview } from './channelPreview';
  import { enterMayTakeFirst, enterTarget, loginFromLink, manyNames, matchChannels } from './channelMatch';
  import { whoParts } from '../../lib/who.svelte';

  interface Props {
    text: string;
    picked: ChannelInfo | null;
    onsubmit: () => void;
  }

  let { text = $bindable(), picked = $bindable(), onsubmit }: Props = $props();

  // V111-29 Follower counts, asked for the selected channel only (V111-37); 0 is Twitch giving none.
  const followerCounts = new FollowerCounts((login) => channelIpc.about(login).then((a) => (a?.followers ? a.followers : null)));

  const DEBOUNCE_MS = 300;
  /** V111-24 The preview follows the selected result after this pause (V111-37: never the hovered one). */
  const PREVIEW_MS = 150;

  let results = $state<ChannelInfo[]>([]);
  let status = $state<'idle' | 'looking' | 'done' | 'error'>('idle');
  let error = $state('');
  let asked = '';
  /** V110-N5 R2-2 An arrow key moved to a hit. */
  let arrowed = false;
  let refused = $state(false);
  let pending: ReturnType<typeof setTimeout> | undefined;

  // Looks up what's typed; picking a result doesn't start a new lookup.
  $effect(() => {
    const input = text.trim();
    return untrack(() => {
      arrowed = false;
      refused = false;
      if (!input) {
        results = [];
        picked = null;
        status = 'idle';
        return;
      }
      // Already showing this channel, e.g. when editing.
      if (picked && [picked.login, picked.id].includes(input.toLowerCase())) return;
      picked = null;
      status = 'looking';
      pending = setTimeout(() => void look(input), DEBOUNCE_MS);
      return () => clearTimeout(pending);
    });
  });

  /** Most suggestions listed. */
  const MAX = 6;

  function fromCard(c: ChannelCard): ChannelInfo {
    const s = c.stream;
    return {
      id: c.id,
      login: c.login,
      name: c.name,
      avatar: c.avatar,
      offlineImage: null,
      stream: s ? { rerun: s.rerun, title: s.title, game: s.game?.name ?? null, viewers: s.viewers, startedAt: s.startedAt } : null,
    };
  }

  async function look(typed: string) {
    asked = typed;
    // A pasted channel link is that channel's login, not a phrase to search for.
    const input = loginFromLink(typed) ?? typed;
    try {
      let failed: unknown = null;
      const [exact, search] = await Promise.all([
        tabsIpc.lookup(input).catch((e) => ((failed = e), [] as ChannelInfo[])),
        input.length >= 2
          ? discoverIpc
              .search(input)
              .then((r) => r.channels.items.map(fromCard))
              .catch(() => [] as ChannelInfo[])
          : Promise.resolve([] as ChannelInfo[]),
      ]);
      if (asked !== typed) return;
      const found = matchChannels(exact, search, input, MAX);
      if (!found.length && failed) throw failed;
      results = found;
      // One match left is the one, and so is an exact name (any case); the rest wait for a choice.
      const q = input.toLowerCase();
      picked = found.length === 1 ? found[0] : (found.find((c) => c.login === q) ?? null);
      status = 'done';
    } catch (e) {
      if (asked !== typed) return;
      error = errorText(e);
      status = 'error';
    }
  }

  async function onkeydown(e: KeyboardEvent) {
    if (enterKey(e)) {
      e.preventDefault();
      // V108-F12 (S3-01) Enter acts on what's typed now: an older list never counts, so flush the lookup first.
      let t = enterTarget(text, asked, status, results, picked);
      if (t === 'wait') {
        const typed = text.trim();
        clearTimeout(pending);
        await look(typed);
        if (text.trim() !== typed) return;
        t = enterTarget(text, asked, status, results, picked);
      }
      // V110-N5 R2-2 Text that can't be a login doesn't take the first fuzzy hit; a hit picked by arrow or exact match does.
      if (t && t !== 'wait' && !enterMayTakeFirst(text, arrowed, t)) {
        refused = true;
        return;
      }
      if (t && t !== 'wait') {
        picked = t;
        onsubmit();
      }
    } else if ((e.key === 'ArrowDown' || e.key === 'ArrowUp') && results.length > 1) {
      e.preventDefault();
      const at = results.findIndex((c) => c.id === picked?.id);
      const step = e.key === 'ArrowDown' ? 1 : -1;
      picked = results[(at + step + results.length) % results.length];
      arrowed = true;
      refused = false;
    }
  }

  const shown = $derived(results.length ? results : picked ? [picked] : []);

  let previewed = $state<ChannelInfo | null>(null);
  /** Login → followers, for the channels selected so far. */
  let counts = $state<Record<string, number>>({});
  // V111-37 Only the selected channel (key or click) gets a preview or a follower fetch; hover does nothing.
  const aim = $derived(shown.length ? picked : null);
  // V111-28 Only a live channel has a preview, and only then is room kept for it: moving between
  // two live ones keeps the box, an offline one shows nothing.
  const reserve = $derived(showsPreview(aim));
  $effect(() => {
    const next = aim;
    if (!next) {
      previewed = null;
      return;
    }
    const t = setTimeout(() => {
      previewed = showsPreview(next) ? next : null;
      if (next.login in counts) return;
      void followerCounts.get(next.login).then((n) => {
        if (n !== null) counts[next.login] = n;
      });
    }, PREVIEW_MS);
    return () => clearTimeout(t);
  });
</script>

<input
  class="field"
  placeholder="Channel name, user id or link"
  spellcheck="false"
  autocomplete="off"
  bind:value={text}
  {onkeydown}
/>

{#if status === 'looking' && !shown.length}
  <Loading />
{:else if status === 'error'}
  <p class="note bad">{error}</p>
{:else if status === 'done' && !results.length}
  <p class="note bad">{manyNames(text) ? 'One channel at a time.' : 'No channel by that name or id.'}</p>
{:else if shown.length}
  {#if refused}<p class="note bad">No channel called that. Pick one below.</p>
  {:else if shown.length > 1}<p class="note">Pick one. Best match first.</p>{/if}
  <div class="pick">
  <div class="results" role="radiogroup" aria-label="Channel">
    {#each shown as c (c.id)}
      <button
        class="result"
        class:on={picked?.id === c.id}
        role="radio"
        aria-checked={picked?.id === c.id}
        onclick={() => ((picked = c), (arrowed = true), (refused = false))}
      >
        <Avatar src={c.avatar} name={c.name} size={32} />
        <span class="who">
          <span class="name">{whoParts(c.login, c.name).name}{#if whoParts(c.login, c.name).extra}<span class="login"> {whoParts(c.login, c.name).extra}</span>{/if}</span>
          <span class="sub">
            {#if c.stream}
              <span class="dot" class:rerun={c.stream.rerun}></span>
              {[c.stream.rerun ? 'Rerun' : 'Live', `${formatNumber(c.stream.viewers)} watching`, c.stream.game]
                .filter(Boolean)
                .join(' · ')}
            {:else}
              {#if rowFollowers(c, picked, counts)}Offline · {followersText(rowFollowers(c, picked, counts) ?? 0)} · id {c.id}{:else}Offline · id {c.id}{/if}
            {/if}
          </span>
        </span>
        {#if picked?.id === c.id}<span class="check"><Icon name="check" size={15} /></span>{/if}
      </button>
    {/each}
  </div>
  {#if reserve}
    <div class="pv"><ChannelPreview channel={previewed} followers={previewed ? (counts[previewed.login] ?? null) : null} /></div>
  {/if}
  </div>
{/if}

<style>
  .field {
    width: 100%;
  }
  .note {
    margin: 8px 0 0;
    color: var(--muted);
    font-size: 0.82rem;
  }
  .bad {
    color: var(--yellow);
  }
  .pick {
    display: flex;
    flex-direction: column;
  }
  /* V111-24 In a short window the preview goes above the list, where the dialog does not scroll it away. */
  @media (max-height: 720px) {
    .pv {
      order: -1;
    }
  }
  .results {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin-top: 8px;
  }
  .result {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 8px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    text-align: left;
  }
  .result:hover {
    border-color: var(--border-strong);
  }
  .result.on {
    border-color: var(--accent-border);
  }
  .who {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .name {
    font-weight: 700;
  }
  .login {
    color: var(--muted);
    font-weight: 500;
  }
  .sub {
    display: flex;
    align-items: center;
    gap: 5px;
    color: var(--muted);
    font-size: 0.78rem;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .dot {
    width: 7px;
    height: 7px;
    flex: none;
    border-radius: 50%;
    background: var(--live);
  }
  .dot.rerun {
    background: var(--yellow);
  }
  .check {
    display: flex;
    color: var(--accent-text);
  }
</style>
