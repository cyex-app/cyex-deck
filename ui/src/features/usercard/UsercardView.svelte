<!-- Usercard (1.36), laid out like the 7TV extension's (V101-05): who someone is on top, your
     buttons (S1), block and hide, the mod bar where you moderate (1.57), then one scroll
     window that fills the rest of the card: their messages here and in the
     logs, and for mods their timeouts, bans, warnings and mod comments (M3). Your own
     nickname and note for them (C3) open from the pencil. Route: `usercard/<channel>/<login>`.
     V111-13 One api.ivr.fi read per card (cached) for last live and the bot chip, roles in other
     channels (roles.tv); Settings > Usercard turns each part off, and off skips its lookup. -->
<script lang="ts">
  import { onDestroy, untrack } from 'svelte';

  import type { ChatMessage } from '../../ipc/bindings/ChatMessage';
  import type { ModHistory } from '../../ipc/bindings/ModHistory';
  import type { Profile } from '../../ipc/bindings/Profile';
  import { chatIpc } from '../../ipc/chat';
  import { modIpc } from '../../ipc/moderation';
  import { accounts } from '../../lib/accounts.svelte';
  import { isOwnCard } from './isMe';
  import { everyShown } from '../../lib/awake';
  import { formatNumber } from '../../lib/format';
  import { settings } from '../../lib/settings.svelte';
  import { dragCard } from '../../lib/window.svelte';
  import { catalogs } from '../chat/catalog.svelte';
  import { mods } from '../modview/moderation.svelte';
  import { standingOf } from '../modview/standing';
  import ActionList from './ActionList.svelte';
  import Actions from './Actions.svelte';
  import Comments from './Comments.svelte';
  import Facts from './Facts.svelte';
  import Header from './Header.svelte';
  import IgnoreHighlights from './IgnoreHighlights.svelte';
  import OtherChannels from './OtherChannels.svelte';
  import OtherRoles from './OtherRoles.svelte';
  import type { IvrUser } from '../../ipc/bindings/IvrUser';
  import { usercardIpc } from '../../ipc/rules';
  import { lookups } from './facts';
  import ModBar from './ModBar.svelte';
  import Timeline from './Timeline.svelte';
  import { theirIds, touches } from './userWatch';
  import { LOCAL_MS, shown } from './optimistic';
  import type { BanStatus } from '../../ipc/bindings/BanStatus';
  import { errorText, rawError } from '../../lib/errors';
  import { needsKind } from '../../lib/gate';
  import type { TokenKind } from '../../ipc/bindings/TokenKind';
  import NeedsSignIn from '../../components/NeedsSignIn.svelte';
  import Loading from '../../components/Loading.svelte';
  import Button from '../../components/Button.svelte';
  import { ownNameColor } from '../chat/ownColor';

  let { route }: { route: string; popout?: boolean } = $props();

  // The route never changes for a window.
  // svelte-ignore state_referenced_locally
  const [, channel = '', login = ''] = route.split('/');
  const REFRESH_MS = 3000;
  /** Twitch's mod logs take a moment to show an action. */
  const LOGS_SETTLE_MS = 1500;

  type Tab = 'messages' | 'timeouts' | 'bans' | 'warnings' | 'comments';
  const KINDS: Record<string, string> = { timeouts: 'TIMEOUT', bans: 'BAN', warnings: 'WARN' };

  let profile = $state<Profile | null | undefined>(undefined);
  let messages = $state.raw<ChatMessage[]>([]);
  let error = $state('');
  // 1.57 The account (if any) that moderates this channel, for the mod bar and tabs; live
  // (V102-21).
  const modAccount = $derived(channel && login !== channel ? mods.moderating(channel) : null);
  let history = $state<ModHistory | null>(null);
  let tab = $state<Tab>('messages');
  let editing = $state(false);
  let logsUrl = $state('');
  let settle: ReturnType<typeof setTimeout> | undefined;

  const note = $derived(profile ? settings.v.chat.users[profile.id] : undefined);
  const isChannel = $derived(login === channel);
  // V109-F64 Your own card has nothing to block, hide or moderate.
  // V109-F70 Any signed-in account, not only the default one.
  const isSelf = $derived(isOwnCard(profile?.id, accounts.list.map((a) => a.userId), modAccount));
  const last = $derived(messages.at(-1));

  const show = $derived(settings.v.chat.usercard);
  // V111-13 Settled when the card opens.
  // svelte-ignore state_referenced_locally
  const ask = lookups(settings.v.chat.usercard);
  let ivr = $state<IvrUser | null | undefined>(undefined);
  if (ask.ivr && login) {
    usercardIpc
      .ivr(login)
      .then((u) => (ivr = u))
      .catch(() => (ivr = null));
  }

  void catalogs.loadGlobal();
  onDestroy(catalogs.loadChannel(channel));
  void load();

  async function load() {
    try {
      profile = await chatIpc.profile(login);
    } catch (e) {
      error = errorText(e);
      profile = null;
    }
  }

  // Their messages from the open chat. V107-R23 With the room shown somewhere, its line
  // events bring a new line at once (a follows view, so it isn't counted as a chat);
  // otherwise it is read every few seconds while the window shows. V107-H1 Only their line
  // ids are kept from that view, not a copy of the room.
  const readMessages = (id: string) =>
    chatIpc
      .userMessages(channel, id)
      .then((m) => (messages = m))
      .catch(() => {});
  $effect(() => {
    const id = profile?.id;
    if (!id) return;
    void readMessages(id);
    let dead = false;
    let stop = () => {};
    const poll = () => {
      // V107-H1 Not while the window is hidden: once when it shows.
      if (!dead) stop = everyShown(() => void readMessages(id), REFRESH_MS);
    };
    chatIpc
      .shown()
      .then((s) => {
        if (dead || !s.chats[channel]) return poll();
        let ids: string[] | null = null;
        let view = 0;
        stop = () => {
          if (view) void chatIpc.close(view);
        };
        chatIpc
          .open(
            channel,
            accounts.current?.userId ?? null,
            [],
            (events) => {
              // Before the snapshot: read once it's in.
              if (ids && touches(events, id, ids)) void readMessages(id);
            },
            true,
          )
          .then((o) => {
            if (dead) return void chatIpc.close(o.view);
            view = o.view;
            // V118-52 The card shows one person's lines: the room isn't seen through it, its tab keeps counting.
            void chatIpc.away(o.view, true);
            ids = theirIds(o.snapshot.messages, id);
            void readMessages(id);
          })
          .catch(poll);
      })
      .catch(poll);
    return () => {
      dead = true;
      stop();
    };
  });

  // M3 Mod history over GQL. V111-47 Where the account can't read it, a line says why.
  let historyNeeds = $state<TokenKind | null>(null);
  function readHistory() {
    if (!modAccount || !profile) return;
    modIpc
      .history(modAccount, channel, profile.id)
      .then((h) => {
        history = h;
        historyNeeds = null;
        // V107-R45 The log caught up: it speaks again.
        if (local && !!h.ban === !!local.ban) local = null;
      })
      .catch((e) => (historyNeeds = needsKind(rawError(e))));
  }
  $effect(() => {
    if (modAccount && profile?.id) untrack(readHistory);
    // Unmodded while the card is open: the mod tabs go.
    else if (!modAccount) history = null;
  });
  // V107-R45 What an action just did shows at once; the logs take a moment, so it holds until
  // they agree or LOCAL_MS passes.
  let local = $state<{ ban: BanStatus | null; at: number } | null>(null);
  let localEnds: ReturnType<typeof setTimeout> | undefined;
  const ban = $derived(shown(local, history ? history.ban : undefined, Date.now()));
  function changed(next?: BanStatus | null) {
    if (next !== undefined) {
      local = { ban: next, at: Date.now() };
      clearTimeout(localEnds);
      localEnds = setTimeout(() => (local = null), LOCAL_MS);
    }
    clearTimeout(settle);
    settle = setTimeout(readHistory, LOGS_SETTLE_MS);
  }
  onDestroy(() => {
    clearTimeout(settle);
    clearTimeout(localEnds);
  });

  const lackGql = $derived(!!modAccount && show.modTabs && !history && (historyNeeds === 'gql' || !accounts.hasGql(modAccount)));
  const tabs = $derived<{ key: Tab; label: string; count: string }[]>(
    history && show.modTabs
      ? [
          { key: 'messages', label: 'Messages', count: history.messageCount >= 1000 ? '1.000+' : formatNumber(history.messageCount) },
          { key: 'timeouts', label: 'Timeouts', count: formatNumber(history.timeouts) },
          { key: 'bans', label: 'Bans', count: formatNumber(history.bans) },
          { key: 'warnings', label: 'Warnings', count: formatNumber(history.warnings) },
          { key: 'comments', label: 'Comments', count: formatNumber(history.comments.length) },
        ]
      : [],
  );

  /** V107-R35 The card moves its window from anywhere that isn't a control, text the user
   *  types or the scroll window of messages and actions (`dragCard`, shared with V108-C27). */
  const drag = (e: MouseEvent) => dragCard(e, '.data > :not(.tabs)');

  function saveNote(field: 'nickname' | 'note' | 'color', value: string) {
    if (!profile) return;
    const current = note ?? { nickname: '', note: '', color: '' };
    if (current[field] === value.trim()) return;
    void settings.patch('chat', { users: { [profile.id]: { ...current, [field]: value.trim() } } });
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="card" onmousedown={drag}>
  {#if profile === undefined}
    <Loading />
  {:else if profile === null}
    <p class="muted">{error || `No user called ${login}.`}</p>
  {:else}
    <div class="top">
      <Header
        {profile}
        {channel}
        badges={last?.sender?.badges ?? []}
        color={ownNameColor(note?.color) ?? last?.sender?.color ?? null}
        {isChannel}
        {logsUrl}
        bind:editing
        verifiedBot={!!ivr?.verifiedBot}
        {isSelf}
      />
      <Facts {profile} {channel} {ivr} account={modAccount} />
      {#if ask.roles && show.roles}
        <OtherRoles userId={profile.id} {channel} />
      {/if}
      {#if ask.otherMods && show.otherModCounts && !isChannel && accounts.current}
        <OtherChannels {channel} userId={profile.id} account={accounts.current.userId} />
      {/if}
      {#if !isChannel && !isSelf}
        <Actions {profile} {channel} />
        {#if modAccount}
          <ModBar
            {profile}
            {channel}
            account={modAccount}
            {ban}
            onchange={changed}
            is={standingOf(last?.sender?.badges)}
          />
        {/if}
      {:else if !isSelf}
        <!-- The streamer in their own chat: no buttons, but their mentions can be ignored too. -->
        <div class="tick"><IgnoreHighlights {profile} /></div>
      {/if}
    </div>

    <div class="data">
      {#if editing}
        <div class="note">
          <label class="label" for="nick">Nickname</label>
          <input
            id="nick"
            class="field"
            maxlength="25"
            placeholder="Only you see this"
            value={note?.nickname ?? ''}
            onchange={(e) => saveNote('nickname', e.currentTarget.value)}
          />
          <!-- V108-N08 Their name in your colour (made readable like Twitch's). -->
          <label class="label" for="own-color">Name color</label>
          <div class="swatch-row">
            <input
              id="own-color"
              type="color"
              class="swatch"
              value={note?.color || last?.sender?.color.dark || '#808080'}
              onchange={(e) => saveNote('color', e.currentTarget.value)}
            />
            <Button small variant="ghost" disabled={!note?.color} onclick={() => saveNote('color', '')}>Use theirs</Button>
          </div>
          <label class="label" for="note">Note</label>
          <textarea
            id="note"
            class="field"
            maxlength="500"
            rows="4"
            placeholder="Private, kept on this PC"
            value={note?.note ?? ''}
            onchange={(e) => saveNote('note', e.currentTarget.value)}
          ></textarea>
        </div>
      {:else if lackGql}
        <p class="needs"><NeedsSignIn kind="gql" account={modAccount} text="Mod history needs it." /></p>
      {:else if tabs.length}
        <nav class="tabs">
          {#each tabs as t (t.key)}
            <button class:on={tab === t.key} onclick={() => (tab = t.key)}>
              <span class="count">{t.count}</span>{t.label}
            </button>
          {/each}
        </nav>
      {/if}
      {#if history && tabs.length && !editing && tab === 'comments'}
        <Comments comments={history.comments} {channel} account={modAccount ?? ''} targetId={profile.id} onchange={changed} />
      {:else if history && tabs.length && !editing && tab !== 'messages'}
        <ActionList
          actions={history.actions.filter((a) => a.kind === KINDS[tab])}
          empty={`No ${tab} here.`}
        />
      {/if}
      <!-- Kept while other tabs show, so the logs aren't read again. -->
      <div class="pane" class:gone={editing || (tabs.length > 0 && tab !== 'messages')}>
        <Timeline
          {channel}
          userId={profile.id}
          login={profile.login}
          name={profile.login}
          live={messages}
          bind:url={logsUrl}
          {modAccount}
          account={modAccount ?? accounts.current?.userId ?? null}
        />
      </div>
    </div>
  {/if}
</div>

<style>
  .card {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    -webkit-user-select: text;
    user-select: text;
  }
  /* V111-18 Never scrolls or clips: header, facts, roles and mod buttons take what they need
     and the logs below give way first. The window's minimum height (windows/usercard.rs)
     is sized so this part always fits; only the logs and an open role list scroll. */
  .top {
    flex: none;
  }
  .tick {
    display: flex;
    padding: 0 14px 8px;
  }
  .data {
    display: flex;
    flex: 1 1 0;
    /* V111-18 The logs give way to a tall badge row, but never below this. */
    min-height: 3.5rem;
    flex-direction: column;
    border-top: 1px solid var(--border);
    background: var(--page);
  }
  .needs {
    flex: none;
    margin: 0;
    padding: 6px 8px;
    border-bottom: 1px solid var(--border);
    background: var(--surface);
  }
  .tabs {
    display: grid;
    grid-template-columns: repeat(5, 1fr);
    gap: 2px;
    flex: none;
    padding: 3px;
    border-bottom: 1px solid var(--border);
    background: var(--surface);
  }
  .tabs button {
    display: flex;
    flex-direction: column;
    align-items: center;
    padding: 5px 2px 4px;
    background: none;
    border: 0;
    border-radius: var(--r-control);
    color: var(--muted);
    font-size: 0.72rem;
    font-weight: 700;
  }
  .tabs button:hover {
    color: var(--text);
  }
  .tabs .on {
    background: var(--accent-dim);
    color: var(--accent-text);
  }
  .count {
    color: var(--dim);
    font-size: 0.68rem;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
  }
  .pane {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }
  .pane.gone {
    display: none;
  }
  .note {
    flex: 1;
    overflow-y: auto;
    padding: 0 14px 10px;
  }
  .label {
    display: block;
    margin: 10px 0 4px;
  }
  .field {
    width: 100%;
  }
  .swatch-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .swatch {
    width: 40px;
    height: 26px;
    padding: 2px;
    border: 1px solid var(--border-strong);
    border-radius: var(--r-inner-3);
    background: var(--surface);
    cursor: pointer;
  }
  textarea.field {
    height: auto;
    padding: 6px 10px;
    resize: none;
  }
  .muted {
    padding: 12px 14px;
    color: var(--dim);
    font-size: 0.85rem;
  }
</style>
