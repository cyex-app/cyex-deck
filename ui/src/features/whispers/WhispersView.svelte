<!-- 1.26 Whispers: every conversation with its history on the left (search, start a new
     one, archived ones folded away), the open one on the right. In the main window or
     popped out. V111-11 In the main window it is a sheet over the window (ViewSheet), like Settings. -->
<script lang="ts">
  import { tick } from 'svelte';

  import Avatar from '../../components/Avatar.svelte';
  import Button from '../../components/Button.svelte';
  import EmptyState from '../../components/EmptyState.svelte';
  import Icon from '../../components/Icon.svelte';
  import IconButton from '../../components/IconButton.svelte';
  import { openMenuAt } from '../../components/menu.svelte';
  import type { WhisperThread } from '../../ipc/bindings/WhisperThread';
  import { whispersIpc } from '../../ipc/whispers';
  import { ago } from '../../lib/format';
  import { currentWindow } from '../../lib/window.svelte';
  import { gate } from '../../lib/gate.svelte';
  import { toast } from '../../lib/toast.svelte';
  import Conversation from './Conversation.svelte';
  import { whispers } from './whispers.svelte';
  import { errorText } from '../../lib/errors';
  import Loading from '../../components/Loading.svelte';
  import SearchField from '../../components/SearchField.svelte';
  import { whoName } from '../../lib/who.svelte';

  interface Props {
    popout?: boolean;
    /** `whispers` or `whispers/<login>` in a pop-out. */
    route?: string;
    onpopout?: (login: string | null) => void;
    onsignin?: () => void;
    /** V108-F60h Escape (main window only): the page closes. */
    onclose?: () => void;
    /** V111-11 Shown in a sheet over the window: the sheet closes on Escape, and it has a pop-out button. */
    sheet?: boolean;
  }

  let { popout = false, route = '', onpopout, onsignin, onclose, sheet = false }: Props = $props();

  // svelte-ignore state_referenced_locally
  let selected = $state<string | null>(route.split('/')[1] || whispers.wanted);
  let query = $state('');
  let archived = $state(false);
  /** Under this the list and the conversation stack: one at a time, the open one first. */
  const NARROW = 480;
  let width = $state(0);
  const narrow = $derived(width > 0 && width < NARROW);
  // svelte-ignore state_referenced_locally
  let chatOpen = $state(selected !== null);

  const s = $derived(whispers.state);
  const q = $derived(query.trim().toLowerCase().replace(/^@/, ''));
  const shown = $derived(
    s.threads.filter(
      (t) =>
        t.archived === archived &&
        (!q || t.other.login.includes(q) || t.other.name.toLowerCase().includes(q)),
    ),
  );
  const archivedCount = $derived(s.threads.filter((t) => t.archived).length);
  /** A new conversation: what's typed is a login nobody's in the list with. */
  const fresh = $derived(
    /^[a-z0-9_]{2,25}$/.test(q) && !s.threads.some((t) => t.other.login === q) ? q : null,
  );

  $effect(() => {
    void whispers.start();
  });

  // A pop-out is titled after the open conversation.
  $effect(() => {
    if (!popout) return;
    const o = selected ? s.threads.find((t) => t.other.login === selected)?.other : undefined;
    const other = o ? whoName(o.login, o.name) : selected;
    void currentWindow.setTitle(other ? `Whispers · ${other}` : 'Whispers');
  });

  // Someone asked for a conversation (a name's menu, a toast, an inline line).
  $effect(() => {
    if (whispers.asks && whispers.wanted) {
      selected = whispers.wanted;
      chatOpen = true;
    }
  });

  let root = $state<HTMLElement>();

  // V108-F60h Opened from the title bar (or a hotkey), focus goes in: the first thread, else
  // the search. Not stolen from a field the user is typing in.
  $effect(() => {
    if (popout || !root) return;
    const r = root;
    void tick().then(() => {
      const a = document.activeElement as HTMLElement | null;
      // V111-11 The sheet's own box holds focus when it opens: that isn't a field being typed in.
      if (a && a !== document.body && !a.closest('[data-whispers-toggle]') && !a.matches('[role="dialog"]') && a.offsetParent !== null) return;
      const live = 'aside:not([hidden])';
      (r.querySelector<HTMLElement>(`${live} .thread`) ?? r.querySelector<HTMLElement>(`${live} input`))?.focus();
    });
  });

  function onkeydown(e: KeyboardEvent) {
    if (e.key !== 'Escape' || e.defaultPrevented || e.isComposing || popout || !onclose) return;
    if ((e.target as HTMLElement).closest('textarea, [contenteditable]')) return;
    e.preventDefault();
    onclose();
  }

  function pick(login: string) {
    selected = login;
    query = '';
    chatOpen = true;
  }

  function more(e: MouseEvent) {
    openMenuAt(e, [
      {
        label: 'Mark all read',
        icon: 'checkCheck',
        disabled: !s.unread,
        run: () => whispersIpc.readAll().catch((err) => toast.error(errorText(err))),
      },
      {
        label: 'Block whispers from strangers',
        icon: 'lock',
        note: s.history ? 'Only people you follow or whispered can whisper you.' : undefined,
        checked: s.blockStrangers,
        ...(s.history ? {} : { lock: 'gql' as const, lockAccount: s.account?.id }),
        run: () => whispersIpc.blockStrangers(!s.blockStrangers).catch((err) => gate.fail(err, s.account?.id)),
      },
      ...(!popout && !sheet && onpopout ? ['separator' as const, { label: 'Pop out', icon: 'popout' as const, run: () => onpopout(selected) }] : []),
    ]);
  }

  function onscroll(e: Event) {
    const el = e.currentTarget as HTMLElement;
    if (s.more && !s.loading && el.scrollHeight - el.scrollTop - el.clientHeight < 80) void whispersIpc.more();
  }

  const preview = (t: WhisperThread) => (t.lastOwn ? `You: ${t.lastText}` : t.lastText);
</script>

{#if !s.account && whispers.failed}
  <div class="none">
    <EmptyState icon="whisper" text="Couldn’t load whispers. {whispers.failed}" />
    <Button variant="primary" onclick={() => void whispers.start()}>Retry</Button>
  </div>
{:else if !s.account}
  <div class="none">
    <EmptyState icon="whisper" text="Sign in to whisper. With Extra Twitch features, your past whispers load too." />
    {#if onsignin}<Button variant="primary" icon="login" onclick={onsignin}>Sign in</Button>{/if}
  </div>
{:else}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="whispers" class:narrow bind:clientWidth={width} bind:this={root} {onkeydown}>
    <aside hidden={narrow && chatOpen}>
      <div class="top">
        <div class="search"><SearchField bind:value={query} label="Search or start a conversation" /></div>
        <IconButton icon="more" label="Options" hint="Mark all read, and who may whisper you." onclick={more} />
        {#if sheet && onpopout}
          <IconButton icon="popout" label="Pop out" hint="Opens whispers in their own window." onclick={() => onpopout(selected)} />
        {/if}
      </div>
      <div class="threads" {onscroll}>
        {#if fresh}
          <button class="thread new" onclick={() => pick(fresh)}>
            <span class="plus"><Icon name="plus" size={16} /></span>
            <span class="who"><span class="name">Whisper {fresh}</span></span>
          </button>
        {/if}
        {#each shown as t (t.id)}
          <button
            class="thread"
            class:on={selected === t.other.login}
            class:unread={t.unread > 0}
            style="--cd:{t.other.color.dark};--cl:{t.other.color.light}"
            onclick={() => pick(t.other.login)}
          >
            <Avatar src={t.other.avatar} name={t.other.name} size={32} />
            <span class="who">
              <span class="line1">
                <span class="name">{whoName(t.other.login, t.other.name)}</span>
                {#if t.muted}<Icon name="bellOff" size={12} />{/if}
                <span class="when">{t.lastTs ? ago(t.lastTs) : ''}</span>
              </span>
              <span class="line2">
                <span class="last">{preview(t)}</span>
                {#if t.unread}<span class="badge">{t.unread > 99 ? '99+' : t.unread}</span>{/if}
              </span>
            </span>
          </button>
        {:else}
          {#if !fresh}{#if s.loading}<Loading rows={4} />{:else}<p class="empty">{q ? 'Nobody by that name.' : 'No whispers yet.'}</p>{/if}{/if}
        {/each}
        {#if archivedCount || archived}
          <button class="fold" onclick={() => (archived = !archived)}>
            {archived ? 'Back to conversations' : `Archived (${archivedCount})`}
          </button>
        {/if}
      </div>
    </aside>
    <section hidden={narrow && !chatOpen}>
      {#if narrow && selected}
        <button class="back" onclick={() => (chatOpen = false)}><Icon name="chevronLeft" size={14} /> Conversations</button>
      {/if}
      {#if selected}
        {#key selected}
          <Conversation login={selected} account={s.account.id} history={s.history} />
        {/key}
      {:else}
        <EmptyState icon="whisper" text="Pick a conversation, or type a name to start one." />
      {/if}
    </section>
  </div>
{/if}

<style>
  .none {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 12px;
  }
  .whispers {
    flex: 1;
    display: grid;
    /* V110-F101 minmax(0, …): a long preview line must not widen the track past a 320 px window. */
    grid-template-columns: minmax(220px, 300px) minmax(0, 1fr);
    container-type: inline-size;
    min-height: 0;
    min-width: 0;
  }
  .whispers.narrow {
    grid-template-columns: minmax(0, 1fr);
  }
  /* V110-F101 The row date goes first when it gets tight. */
  @container (max-width: 359px) {
    .when {
      display: none;
    }
  }
  aside[hidden],
  section[hidden] {
    display: none;
  }
  .back {
    display: flex;
    align-items: center;
    gap: 4px;
    align-self: flex-start;
    margin: 6px 8px 0;
    padding: 4px 6px;
    background: none;
    border: 0;
    border-radius: var(--r-control);
    color: var(--muted);
    font-size: 12px;
  }
  .back:hover {
    color: var(--text);
    background: var(--surface-hover);
  }
  aside {
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
    border-right: 1px solid var(--border);
    background: var(--page);
  }
  .top {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 8px;
  }
  .search {
    flex: 1;
    min-width: 0;
  }
  .threads {
    flex: 1;
    min-width: 0;
    overflow-x: hidden;
    overflow-y: auto;
    padding: 0 6px 8px;
  }
  .thread {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    min-width: 0;
    padding: 7px 8px;
    background: none;
    border: 0;
    border-radius: var(--r-inner-3);
    text-align: left;
  }
  .thread:hover {
    background: var(--surface-hover);
  }
  .thread.on {
    background: var(--accent-dim);
  }
  .plus {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border-radius: 50%;
    background: var(--surface);
    color: var(--accent-text);
  }
  .who {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .line1,
  .line2 {
    display: flex;
    align-items: center;
    gap: 5px;
    min-width: 0;
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: color-mix(in srgb, var(--cd, var(--text)) var(--name-own), var(--text));
    font-weight: 600;
  }
  :global(:root[data-theme='light']) .thread .name {
    color: color-mix(in srgb, var(--cl, var(--text)) var(--name-own), var(--text));
  }
  .new .name {
    color: var(--accent-text);
  }
  .when {
    margin-left: auto;
    flex: none;
    color: var(--dim);
    font-size: 11px;
  }
  .last {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--dim);
    font-size: 12px;
  }
  .unread .last {
    color: var(--text);
  }
  .badge {
    flex: none;
    min-width: 17px;
    padding: 0 5px;
    border-radius: var(--r-pill);
    background: var(--accent);
    color: var(--accent-ink);
    font-size: 10px;
    font-weight: 700;
    line-height: 17px;
    text-align: center;
  }
  .empty {
    margin: 20px 0;
    color: var(--dim);
    text-align: center;
  }
  .fold {
    width: 100%;
    margin-top: 6px;
    padding: 6px;
    background: none;
    border: 0;
    color: var(--muted);
    font-size: 12px;
  }
  .fold:hover {
    color: var(--text);
  }
  section {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    background: var(--page);
  }
  /* V119-30 On glass the open conversation lies on a calmer ground; the list beside it is the pane. */
  :global(:root[data-panes] [data-frost]) section {
    background: var(--box);
    border-radius: var(--r-control);
  }
</style>
