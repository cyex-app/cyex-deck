<!-- 1.14 Channel field: a name, user id or twitch.tv link, searched as you type. Suggestions come
     from Twitch's search plus the exact match (offline too), best match first (`matchChannels`).
     Nothing is picked until one result is left or you choose; Enter takes the first and adds it, arrows move.
     V116-23 `float`: the suggestions and the preview float over the page (fixed, on the body), so
     whatever is under the field never moves while you type. -->
<script lang="ts">
  import { enterKey } from '../../lib/keys';
  import { untrack } from 'svelte';

  import Avatar from '../../components/Avatar.svelte';
  import Icon from '../../components/Icon.svelte';
  import Loading from '../../components/Loading.svelte';
  import { glass } from '../../design/glass';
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
  import { floating } from '../../lib/place';
  import { whoParts } from '../../lib/who.svelte';

  interface Props {
    text: string;
    picked: ChannelInfo | null;
    onsubmit: () => void;
    /** V116-23 Suggestions and preview float over the page instead of pushing it down. */
    float?: boolean;
    /** V116-23 What the floating boxes keep clear of: the field's whole row (field and Add button). */
    row?: HTMLElement;
    /** V118-83 Several in one go: Enter or a click hands a channel over and empties the field for
     *  the next one; Enter in the empty field is done. */
    several?: { add: (c: ChannelInfo) => void; done: () => void };
  }

  let { text = $bindable(), picked = $bindable(), onsubmit, float = false, row, several }: Props = $props();
  /** The field's width, which the suggestions take. */
  let fieldW = $state(0);

  /** The preview card's height, about: less room than this under the field and it moves up. */
  const CARD_ROOM = 300;
  let field = $state<HTMLInputElement>();
  let pop = $state<HTMLElement>();
  /** V116-23 Floating: shown while the field has the focus or you are choosing; a click elsewhere closes it. */
  let open = $state(true);

  /** On the body, so no clipped or contained ancestor cuts it off or moves its fixed box. */
  function toBody(node: HTMLElement) {
    document.body.appendChild(node);
    return { destroy: () => node.remove() };
  }
  $effect(() => {
    if (!float || !open) return;
    const away = (e: MouseEvent) => {
      const t = e.target as Node;
      if (field?.contains(t) || pop?.contains(t) || (t instanceof Element && t.closest('[data-picker-card]'))) return;
      open = false;
    };
    addEventListener('mousedown', away, true);
    return () => removeEventListener('mousedown', away, true);
  });
  /** What the preview card keeps clear of: the suggestions, and in a window too short to hold it
   *  under the field row, the row's Add button as well (the card then moves up beside both). */
  let cardAnchor = $state<Element | { left: number; top: number; right: number; bottom: number }>();
  $effect(() => {
    if (!float || !pop) return;
    const node = pop;
    const calc = () => {
      const p = node.getBoundingClientRect();
      const end = row?.lastElementChild?.getBoundingClientRect().right ?? p.right;
      cardAnchor = innerHeight - p.top < CARD_ROOM ? { left: p.left, top: p.top, right: Math.max(p.right, end), bottom: p.bottom } : node;
    };
    calc();
    addEventListener('resize', calc);
    return () => removeEventListener('resize', calc);
  });
  // Typing opens it again.
  $effect(() => {
    void text;
    untrack(() => (open = true));
  });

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

  function hand(c: ChannelInfo) {
    several!.add(c);
    text = '';
    asked = ''; // an answer still on its way is for the old text
    field?.focus();
  }

  async function onkeydown(e: KeyboardEvent) {
    if (enterKey(e)) {
      e.preventDefault();
      if (several && !text.trim()) return void (e.repeat || several.done());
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
        if (several) return hand(t);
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
  bind:this={field}
  bind:offsetWidth={fieldW}
  bind:value={text}
  onfocus={() => (open = true)}
  {onkeydown}
/>

{#snippet listing()}
{#if status === 'looking' && !shown.length}
  <Loading />
{:else if status === 'error'}
  <p class="note bad">{error}</p>
{:else if status === 'done' && !results.length}
  <p class="note bad">{manyNames(text) ? (several ? 'One name at a time, Enter after each.' : 'One channel at a time.') : 'No channel by that name or id.'}</p>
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
        onclick={() => (several ? hand(c) : ((picked = c), (arrowed = true), (refused = false)))}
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
  {#if reserve && !float}
    <div class="pv"><ChannelPreview channel={previewed} followers={previewed ? (counts[previewed.login] ?? null) : null} /></div>
  {/if}
  </div>
{/if}
{/snippet}

{#if float}
  {#if open && (status !== 'idle' || shown.length)}
    <div
      class="pop"
      data-frost
      use:glass
      data-picker-card
      bind:this={pop}
      use:toBody
      style:width="{fieldW}px"
      use:floating={{ anchor: row ?? field, side: 'below', align: 'start', gap: 4 }}
    >
      {@render listing()}
    </div>
    {#if previewed}
      <div class="pcard" data-frost use:glass data-picker-card use:toBody use:floating={{ anchor: cardAnchor, side: 'right', align: 'start', gap: 8, rigid: true }}>
        <ChannelPreview stacked channel={previewed} followers={counts[previewed.login] ?? null} />
      </div>
    {/if}
  {/if}
{:else}
  {@render listing()}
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
  /* V116-23 The floating suggestions: an elevated popover under the field, the preview a card
     beside it. Fixed to the window; `floating` keeps both inside it and off the field. */
  .pop,
  .pcard {
    position: fixed;
    z-index: var(--z-popover);
    box-sizing: border-box;
    padding: 4px;
    background: var(--elevated);
    border: 1px solid var(--border-strong);
    border-radius: var(--r-surface);
    box-shadow: var(--shadow-pop);
  }
  .pcard {
    width: 240px;
    padding: 8px;
  }
  .pop .note {
    margin: 0;
    padding: 6px 8px;
  }
  .pop .results {
    margin-top: 0;
    gap: 2px;
  }
  .pop .result {
    background: none;
    border-color: transparent;
  }
  .pop .result:hover {
    background: var(--row-hover);
  }
  .pop .result.on {
    background: var(--accent-dim);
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
    border-radius: var(--r-inner-3);
    text-align: left;
  }
  .result:hover {
    border-color: var(--border-strong);
  }
  .result.on {
    background: var(--accent-dim);
  }
  .who {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .name {
    overflow: hidden;
    font-weight: 700;
    text-overflow: ellipsis;
    white-space: nowrap;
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
