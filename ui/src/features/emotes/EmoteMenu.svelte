<!-- 1.40 Emote menu: favorites and most used (C12), Twitch by channel and kind with the
     channel's locked emotes (E5), 7TV, BTTV, FFZ, and emoji (E1). Click puts an emote in
     the message box; right-click keeps it in favorites. Sub emotes above tier 1 carry a
     tier mark; a locked one opens its card instead (1.41). GIFs (1.43) get a tab where
     this account can send them. Arrow keys move between cells. -->
<script lang="ts">
  import { imgDecoding } from '../../lib/platform';
  import { onMount } from 'svelte';

  import Icon from '../../components/Icon.svelte';
  import { openMenu } from '../../components/menu.svelte';
  import SearchField from '../../components/SearchField.svelte';
  import { hideTip, showTip, tooltip } from '../../components/tooltip.svelte';
  import { frosted } from '../../design/glass';
  import type { EmoteKey } from '../../ipc/bindings/EmoteKey';
  import type { EmoteMenu } from '../../ipc/bindings/EmoteMenu';
  import type { MenuEmote } from '../../ipc/bindings/MenuEmote';
  import { density } from '../../lib/density.svelte';
  import { focus } from '../../lib/focus.svelte';
  import { settings } from '../../lib/settings.svelte';
  import { emoteImg, emoteLarge } from '../chat/urls';
  import { emojiGroups, emojiLabel, findEmoji, type Emoji, type EmojiGroup } from './emoji';
  import EmojiImg from '../chat/EmojiImg.svelte';
  import { type CardTarget, PROVIDER_NAMES, emoteKey, emoteRatio } from './emotes';
  import { pickerTabs, type ProviderTab, cellHint, cellKey, pick, runs, searchCapped, tierMark, usable, usageRank } from './menu';
  import EmoteCard from './EmoteCard.svelte';
  import { emoteMenu, forgetEmoteMenu, onMenuStale } from './menus';
  import EditBar from './edit/EditBar.svelte';
  import { emoteEditMenu } from './edit/menu';
  import { type EditForm, removeHere } from './edit/run';
  import { errorText, sentence } from '../../lib/errors';
  import { enterKey, uniqueKeys } from '../../lib/keys';
  import Loading from '../../components/Loading.svelte';
  import type { GifInfo } from '../../ipc/bindings/GifInfo';
  import { chatxIpc } from '../../ipc/chatx';
  import { emotesIpc } from '../../ipc/emotes';
  import { ARROWS, moveFocus } from '../../lib/gridNav';
  import type { ChatRoom } from '../chat/room.svelte';
  import GifPicker from './GifPicker.svelte';
  import { showGifTab } from './gifs';

  interface Props {
    login: string;
    account: string | null;
    oninsert: (text: string) => void;
    /** 1.43 The chat this menu sends GIFs to; none in whispers. */
    room?: ChatRoom;
    onclose?: () => void;
  }

  let { login, account, oninsert, room, onclose }: Props = $props();

  type Tab = 'favorites' | ProviderTab | 'emoji' | 'gifs';
  /** V101-12 Twitch the first time, then the tab used last. A new key starts everyone
   * on Twitch once. */
  const TAB_KEY = 'cyex.emoteTab';

  let menu = $state<EmoteMenu | null>(null);
  let error = $state('');
  let emoji = $state<EmojiGroup[] | null>(null);
  let query = $state('');
  let tab = $state<Tab>(readTab());
  /** Big sections draw this many cells, then a "Show more" (nothing else is windowed here). */
  const CAP = 240;
  /** V107-MI Search shows this many emotes at most. */
  const FOUND_CAP = 200;
  let extra = $state<Record<string, number>>({});
  const cap = (id: string) => CAP + (extra[id] ?? 0);

  const theme = $derived(settings.v.appearance.theme);
  const saved = $derived(settings.v.emotes);
  const have = $derived(menu ? usable(menu) : new Map<string, MenuEmote>());
  const favEmotes = $derived(pick(saved.favorites, have));
  const favEmoji = $derived(saved.favorites.filter((k) => k.source === 'emoji'));
  const used = $derived(pick(saved.usage.map((u) => u.emote), have).slice(0, 30));
  const favorite = $derived(new Set(saved.favorites.map((k) => emoteKey(k.source, k.id))));
  /** 1.43 `undefined` while asking. */
  let gifInfo = $state<GifInfo | null | undefined>(undefined);
  const gifsOk = $derived(showGifTab(gifInfo, room?.state.emoteOnly ?? false));
  const tabs = $derived<Tab[]>([
    'favorites',
    ...pickerTabs().filter((t) => t === 'twitch' || (menu?.[t].length ?? 0) > 0),
    'emoji',
    ...(gifsOk ? (['gifs'] as const) : []),
  ]);
  /** The last tab, unless it isn't here (GIFs in another channel). GIFs wait for their answer. */
  const current = $derived<Tab>(tabs.includes(tab) || (tab === 'gifs' && gifInfo === undefined) ? tab : 'twitch');
  /** V110-F93 A pasted wall of text is cut before it is echoed back. */
  const echo = (q: string) => (q.trim().length > 40 ? `${q.trim().slice(0, 40)}…` : q.trim());
  const searchingEmotes = $derived(!!query.trim() && current !== 'gifs');
  const rank = $derived(usageRank(saved.usage));
  const found = $derived(menu && query.trim() ? searchCapped(menu, query, FOUND_CAP, rank) : { groups: [], cut: false });
  const groups = $derived(found.groups);
  const foundCount = $derived(groups.reduce((n, g) => n + g.emotes.length, 0));
  const foundEmoji = $derived(emoji && query.trim() ? findEmoji(emoji, query.trim(), 40) : []);
  const foundEmojiKeys = $derived(uniqueKeys(foundEmoji, (e) => e.char));

  onMount(() => {
    // A tip current for one of the cells shouldn't outlive the menu.
    return hideTip;
  });

  function load() {
    emoteMenu(login, account)
      .then((m) => (menu = m))
      .catch((e) => (error = errorText(e)));
  }

  onMount(load);

  // V108-C35 New Twitch emotes (a hype train, a points unlock) show while the menu is open.
  onMount(() => {
    const off = emotesIpc.onMineChanged((a) => {
      if (a !== account) return;
      forgetEmoteMenu(login);
      load();
    });
    // V113-33 So do emotes added or removed live in this channel.
    const stale = onMenuStale((l) => {
      if (!l || l === login) load();
    });
    return () => {
      stale();
      void off.then((f) => f());
    };
  });

  onMount(() => {
    if (!room?.view) return void (gifInfo = null);
    chatxIpc
      .gifInfo(room.view)
      .then((i) => (gifInfo = i))
      .catch(() => (gifInfo = null));
  });

  /** Down from the search box into the cells; arrows between them; up from the top row
   * back to the search box. Cells come from the one section and its neighbours. */
  function onkeydown(e: KeyboardEvent) {
    if ((e.key === 'Home' || e.key === 'End') && !e.altKey && !e.metaKey && !e.shiftKey) {
      const target = e.target as HTMLElement;
      if (target.matches('.cell, .gif') && target.closest('.grid')) {
        e.preventDefault();
        // U4-6 Home/End: the row's first/last cell; with Ctrl, the list's.
        const all = [...(e.currentTarget as HTMLElement).querySelectorAll<HTMLElement>('.body .cell, .body .gif')];
        const row = e.ctrlKey ? all : all.filter((c) => c.offsetTop === target.offsetTop && c.offsetParent === target.offsetParent);
        (e.key === 'Home' ? row[0] : row[row.length - 1])?.focus();
      }
      return;
    }
    const dir = ARROWS[e.key];
    if (!dir || e.altKey || e.ctrlKey || e.metaKey) return;
    const t = e.target as HTMLElement;
    const root = e.currentTarget as HTMLElement;
    if (t instanceof HTMLInputElement && t.closest('.top')) {
      if (dir !== 'down') return;
      const first = root.querySelector<HTMLElement>('.body .cell, .body .gif');
      if (!first) return;
      e.preventDefault();
      first.focus();
      return;
    }
    const grid = t.closest('.grid');
    if (!grid || !t.matches('.cell, .gif')) return;
    e.preventDefault();
    // V114-33 A section can hold several grids (runs under headings): the whole section counts.
    const sec = grid.closest('section');
    const near = [sec?.previousElementSibling, sec ?? grid, sec?.nextElementSibling];
    const cells = near.flatMap((n) => (n ? [...n.querySelectorAll<HTMLElement>('.cell, .gif')] : []));
    if (!moveFocus(cells, t, dir) && dir === 'up') root.querySelector<HTMLInputElement>('.top input')?.focus();
  }

  /** V107-N1d Enter in the search box takes the first match, like Tab does in the message box. */
  function pickFirst(e: KeyboardEvent) {
    if (!enterKey(e) || !query || current === 'gifs') return;
    const first = (e.currentTarget as HTMLElement).closest('.menu')?.querySelector<HTMLElement>('.body .cell:not(.locked)');
    if (!first) return;
    e.preventDefault();
    first.click();
  }

  /** V106-31/32 The add/rename strip; the emote it is about. */
  type Editing = {
    emote: { id: string; name: string };
    mode: EditForm;
  };
  let editing = $state<Editing | null>(null);

  /** E5 A locked emote's card: it can't go in the message box. */
  let card = $state<CardTarget | null>(null);

  function pickCell(m: MenuEmote, el: HTMLElement) {
    if (!m.locked) return oninsert(m.name);
    hideTip();
    card = {
      emote: { provider: m.provider, id: m.id, name: m.name, animated: m.animated, size: m.size ?? undefined },
      stack: [],
      rect: el.getBoundingClientRect(),
    };
  }

  function edited() {
    editing = null;
    forgetEmoteMenu(login);
    load();
  }

  $effect(() => {
    if ((current === 'emoji' || searchingEmotes) && !emoji) void emojiGroups().then((g) => (emoji = g));
  });

  function readTab(): Tab {
    try {
      return (localStorage.getItem(TAB_KEY) as Tab) || 'twitch';
    } catch {
      return 'twitch';
    }
  }

  /** fg-2 A tab that's focused (or picked) is whole in view. */
  function reveal(e: FocusEvent) {
    (e.currentTarget as HTMLElement).scrollIntoView({ block: 'nearest', inline: 'nearest' });
  }

  function choose(t: Tab) {
    tab = t;
    query = '';
    try {
      localStorage.setItem(TAB_KEY, t);
    } catch {
      // Only a convenience.
    }
  }

  function label(t: Tab): string {
    if (t === 'favorites') return 'Favorites';
    if (t === 'emoji') return 'Emoji';
    if (t === 'gifs') return 'GIFs';
    return PROVIDER_NAMES[t];
  }

  /** Right-click: favorite, plus the 7TV edits when there are any (V106-31/32). */
  async function openEmoteMenu(e: MouseEvent, key: EmoteKey) {
    e.preventDefault();
    const at = { clientX: e.clientX, clientY: e.clientY };
    const extra = await emoteEditMenu(account, login, { id: key.id, name: key.name, provider: key.source }, {
      add: (t, ownName) => (editing = { emote: key, mode: { kind: 'add', target: t, ownName } }),
      rename: (h) => (editing = { emote: key, mode: { kind: 'rename', here: h } }),
      remove: (h) =>
        void removeHere(account!, login, key.id, h).then((f) => {
          if (!f) edited();
        }),
    });
    if (!extra) return;
    const k = emoteKey(key.source, key.id);
    const on = favorite.has(k);
    openMenu(at, [
      {
        label: on ? 'Unfavorite' : 'Favorite',
        icon: on ? 'starFilled' : 'star',
        run: () =>
          void settings.patch('emotes', {
            favorites: on
              ? saved.favorites.filter((f) => emoteKey(f.source, f.id) !== k)
              : [...saved.favorites, key],
          }),
      },
      ...extra,
    ]);
  }

  // Tooltips are delegated, like in chat.
  function onmouseover(e: MouseEvent) {
    const el = (e.target as HTMLElement).closest<HTMLElement>('[data-tip]');
    if (el) showTip(el, { label: el.dataset.tip ?? '', hint: el.dataset.hint, image: el.dataset.tipImg });
  }

  function onmouseout(e: MouseEvent) {
    const from = (e.target as HTMLElement).closest('[data-tip]');
    if (from && !from.contains(e.relatedTarget as Node)) hideTip();
  }

  /** V110-U61 A picture already in the cache is done before `onload` is wired. */
  function loaded(img: HTMLImageElement) {
    if (img.complete && img.naturalWidth > 0) img.parentElement?.removeAttribute('data-loading');
  }
</script>

{#snippet more(id: string, total: number)}
  {#if total > cap(id)}
    <button class="more" onclick={() => (extra[id] = (extra[id] ?? 0) + CAP)}>Show more ({total - cap(id)})</button>
  {/if}
{/snippet}

{#snippet emote(m: MenuEmote)}
  {@const img = emoteImg(m.provider, m.id, theme, { animated: m.animated, still: focus.still, scale: density.scale })}
  {@const mark = tierMark(m)}
  <button
    class="cell"
    class:locked={!!m.locked}
    aria-label={m.locked ? `${m.name}, ${m.locked}` : undefined}
    data-tip={m.name}
    data-loading=""
    data-hint={cellHint(m)}
    data-tip-img={emoteLarge(m.provider, m.id, theme, { animated: m.animated })}
    onclick={(e) => pickCell(m, e.currentTarget)}
    oncontextmenu={(e) => openEmoteMenu(e, { source: m.provider, id: m.id, name: m.name })}
  >
    <img
      src={img.src}
      alt={m.name}
      style:aspect-ratio={emoteRatio(m.size)}
      loading="lazy"
      decoding={imgDecoding()}
      use:loaded
      onload={(e) => (e.currentTarget as HTMLImageElement).parentElement?.removeAttribute('data-loading')}
      onerror={(e) => ((e.currentTarget as HTMLImageElement).parentElement!.dataset.broken = '')}
    />
    {#if mark}<span class="tier">{mark}</span>{/if}
    {#if m.locked}<span class="lock"><Icon name="lock" size={12} /></span>{/if}
  </button>
{/snippet}

{#snippet emojiCell(e: Emoji | EmoteKey)}
  {@const char = 'char' in e ? e.char : e.id}
  {@const name = 'char' in e ? e.names[0] : e.name}
  <button
    class="cell emoji"
    data-tip={'char' in e ? emojiLabel(e) : name}
    onclick={() => oninsert(char)}
    oncontextmenu={(ev) => openEmoteMenu(ev, { source: 'emoji', id: char, name })}><EmojiImg {char} /></button
  >
{/snippet}

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="menu" data-frost="panel" use:frosted={'panel'} role="dialog" aria-label="Emotes" tabindex="-1" {onkeydown}>
  <div class="top">
    <SearchField bind:value={query} placeholder={current === 'gifs' ? 'Search GIPHY' : 'Find an emote'} small autofocus onkeydown={pickFirst} />
  </div>
  <!-- fg-2 Favorites and Emoji as icons, so every tab fits; a narrow window scrolls the row. -->
  <div class="tabs" role="tablist">
    {#each tabs as t (t)}
      {@const on = current === t && (t === 'gifs' || !query)}
      {#if t === 'favorites' || t === 'emoji'}
        <button
          role="tab"
          class="icon"
          aria-selected={on}
          aria-label={label(t)}
          class:on
          use:tooltip={label(t)}
          onclick={() => choose(t)}
          onfocus={reveal}><Icon name={t === 'favorites' ? 'star' : 'emote'} size={14} /></button
        >
      {:else}
        <button role="tab" aria-selected={on} class:on onclick={() => choose(t)} onfocus={reveal}><span class="cap-text">{label(t)}</span></button>
      {/if}
    {/each}
  </div>

  <!-- svelte-ignore a11y_mouse_events_have_key_events -->
  <div class="body" class:gifs={current === 'gifs'} {onmouseover} {onmouseout} role="presentation">
    {#if current === 'gifs'}
      {#if gifInfo && room}
        <GifPicker view={room.view} chat="{account}:{login}" {query} onsent={() => onclose?.()} />
      {:else}
        <Loading />
      {/if}
    {:else if error}
      <p class="note">{error}</p>
    {:else if !menu}
      <Loading />
    {:else if searchingEmotes}
      {#if foundCount || foundEmoji.length}
        {#each groups as g (g.tab)}
          <section>
            <h4>{PROVIDER_NAMES[g.tab]}</h4>
            <div class="grid">
              {#each g.emotes as m (cellKey(m))}{@render emote(m)}{/each}
            </div>
          </section>
        {/each}
        {#if foundEmoji.length}
          <section>
            <h4>Emoji</h4>
            <div class="grid">
              {#each foundEmoji as e, i (foundEmojiKeys[i])}{@render emojiCell(e)}{/each}
            </div>
          </section>
        {/if}
        {#if found.cut}<p class="capped">Showing {FOUND_CAP}. Type more to narrow it.</p>{/if}
      {:else}
        <p class="note">Nothing called “{echo(query)}”.</p>
      {/if}
    {:else if current === 'favorites'}
      {#if favEmotes.length || favEmoji.length}
        <section>
          <h4>Favorites</h4>
          <div class="grid">
            {#each favEmotes as m (cellKey(m))}{@render emote(m)}{/each}
            {#each favEmoji as e (e.id)}{@render emojiCell(e)}{/each}
          </div>
        </section>
      {/if}
      {#if used.length}
        <section>
          <h4>Most used</h4>
          <div class="grid">
            {#each used as m (cellKey(m))}{@render emote(m)}{/each}
          </div>
        </section>
      {/if}
      {#if !favEmotes.length && !favEmoji.length && !used.length}
        <p class="note">Right-click an emote to keep it here. The ones you use most show up too.</p>
      {/if}
    {:else if current === 'emoji'}
      {#if emoji}
        {#each emoji as g (g.title)}
          {@const shown = g.emoji.slice(0, cap(g.title))}
          {@const keys = uniqueKeys(shown, (e) => e.char)}
          <section>
            <h4>{g.title}</h4>
            <div class="grid">
              {#each shown as e, i (keys[i])}{@render emojiCell(e)}{/each}
            </div>
            {@render more(g.title, g.emoji.length)}
          </section>
        {/each}
      {:else}
        <Loading />
      {/if}
    {:else}
      {#if current === 'twitch' && menu.twitchNote}<p class="note">{sentence(menu.twitchNote)}</p>{/if}
      {#each menu[current] as s (s.id)}
        <section>
          <h4>
            {#if s.avatar}<img class="avatar" src={s.avatar} alt="" />{/if}
            {s.title}
          </h4>
          <!-- V114-33 Headings inside the section: Twitch by kind and tier, 7TV zero-width first. -->
          {#each runs(current, s.emotes.slice(0, cap(s.id))) as r (r.heading ?? '')}
            {#if r.heading}<h5>{r.heading}</h5>{/if}
            <div class="grid">
              {#each r.emotes as m (cellKey(m))}{@render emote(m)}{/each}
            </div>
          {/each}
          {@render more(s.id, s.emotes.length)}
        </section>
      {/each}
      {#if !menu[current].length && !(current === 'twitch' && menu.twitchNote)}
        <p class="note">No {PROVIDER_NAMES[current]} emotes here.</p>
      {/if}
    {/if}
  </div>
  {#if editing && account}
    <EditBar {account} {login} emote={editing.emote} mode={editing.mode} ondone={edited} oncancel={() => (editing = null)} />
  {/if}
  {#if card}
    {#key card}<EmoteCard target={card} {login} {account} onclose={() => (card = null)} />{/key}
  {/if}
</div>

<style>
  .menu {
    position: relative;
    display: flex;
    flex-direction: column;
    width: min(380px, calc(100vw - 24px));
    height: 380px;
    /* V102-03 Shorter when the window is. */
    flex: 0 1 auto;
    min-height: 0;
    background: var(--elevated);
    border: 1px solid var(--border-strong);
    border-radius: var(--r-surface);
    box-shadow: var(--shadow-pop);
  }
  .top {
    padding: 8px 8px 6px;
  }
  .tabs {
    display: flex;
    gap: 2px;
    padding: 0 8px 6px;
    border-bottom: 1px solid var(--border);
    overflow: auto hidden;
    scrollbar-width: none;
    scroll-padding-inline: 8px;
  }
  .tabs::-webkit-scrollbar {
    display: none;
  }
  .tabs button {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    height: 24px;
    padding: 0 8px;
    background: none;
    border: 0;
    border-radius: var(--r-inner-3);
    color: var(--muted);
    font-size: 0.78rem;
    font-weight: 600;
    white-space: nowrap;
  }
  .tabs .icon {
    width: 28px;
    padding: 0;
  }
  /* Inside the button, so the scrolling row never cuts it. */
  .tabs button:focus-visible {
    outline-offset: -2px;
  }
  .tabs button:hover {
    color: var(--text);
    background: var(--surface-hover);
  }
  .tabs .on,
  .tabs .on:hover {
    color: var(--accent-text);
    background: var(--accent-dim);
  }
  /* V110-F93 In a 320 px window the row still scrolls, but the last tab no longer sits on the edge. */
  @media (max-width: 360px) {
    .tabs button {
      padding: 0 6px;
    }
    .tabs .icon {
      width: 24px;
    }
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    /* V115-S2 Opaque like the menu, so it scrolls on its own layer. */
    background: var(--elevated);
    padding: 4px 8px 8px;
    /* fg-5 Room for a focus ring at the edges. */
    scroll-padding: 6px 0;
  }
  :global(:root[data-panes] [data-frost]) .body {
    background: none;
  }
  /* The GIF grid scrolls itself, for its next pages. */
  .body.gifs {
    display: flex;
    flex-direction: column;
    padding: 0;
    overflow: hidden;
  }
  .menu:focus {
    outline: none;
  }
  .cell:focus-visible {
    background: var(--surface-hover);
  }
  section {
    content-visibility: auto;
    contain-intrinsic-size: auto 120px;
  }
  h4 {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 8px 0 4px;
    color: var(--dim);
    font-size: 0.72rem;
    font-weight: 700;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }
  /* V114-33 A run's heading inside a section: quieter than the section's. */
  h5 {
    margin: 6px 0 3px;
    color: var(--dim);
    font-size: 0.7rem;
    font-weight: 600;
  }
  .avatar {
    width: 16px;
    height: 16px;
    border-radius: var(--r-avatar);
  }
  .grid {
    display: flex;
    flex-wrap: wrap;
    gap: 2px;
  }
  .cell {
    position: relative;
    display: grid;
    place-items: center;
    min-width: 36px;
    height: 36px;
    padding: 2px;
    background: none;
    border: 0;
    border-radius: var(--r-inner-3);
  }
  .cell:hover {
    background: var(--surface-hover);
  }
  /* V107-N11b A picture that won't load shows the name, not the browser's broken-image mark. */
  .cell:global([data-broken]) img {
    display: none;
  }
  .cell:global([data-broken])::after {
    content: attr(data-tip);
    max-width: 64px;
    overflow: hidden;
    color: var(--dim);
    font-size: 0.65rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  /* V110-U61 While the picture loads, the name sits in its place; the cell keeps its size. */
  .cell:global([data-loading]:not([data-broken])) img {
    visibility: hidden;
  }
  .cell:global([data-loading]:not([data-broken]))::after {
    content: attr(data-tip);
    position: absolute;
    inset: 2px;
    display: grid;
    place-items: center;
    overflow: hidden;
    color: var(--dim);
    font-size: 0.65rem;
    text-overflow: ellipsis;
    white-space: nowrap;
    pointer-events: none;
  }
  /* fc-2 Press feedback, instant. */
  .cell:active {
    transform: scale(0.97);
  }
  @media (prefers-reduced-motion: reduce) {
    .cell:active {
      transform: none;
      opacity: 0.7;
    }
  }
  .cell img {
    height: 28px;
    max-width: 84px;
  }
  .emoji {
    font-size: 22px;
    line-height: 1;
    font-family: 'Segoe UI Emoji', 'Apple Color Emoji', 'Noto Color Emoji', sans-serif;
  }
  .locked img {
    filter: grayscale(1);
    opacity: 0.45;
  }
  .tier {
    position: absolute;
    top: 1px;
    right: 1px;
    padding: 1px 4px;
    background: var(--elevated-2);
    border-radius: var(--r-inner-3);
    color: var(--muted);
    font-size: 0.68rem;
    font-weight: 700;
    line-height: 1;
    font-variant-numeric: tabular-nums;
    pointer-events: none;
  }
  .lock {
    position: absolute;
    right: 1px;
    bottom: 1px;
    display: grid;
    place-items: center;
    width: 16px;
    height: 16px;
    background: var(--elevated-2);
    border-radius: 50%;
    color: var(--muted);
    pointer-events: none;
  }
  .more {
    margin: 4px 0 0;
    padding: 4px 8px;
    background: none;
    border: 0;
    color: var(--muted);
    font-size: 0.8rem;
  }
  .more:hover {
    color: var(--text);
  }
  .capped {
    margin: 8px 4px 0;
    color: var(--dim);
    font-size: 0.75rem;
  }
  .note {
    overflow-wrap: anywhere;
    margin: 16px 4px;
    color: var(--dim);
    font-size: 0.85rem;
  }
</style>
