<!-- Add or edit a tab (1.14, 1.16, 1.17, 1.18, 1.22): the channel, stream and/or chat,
     the account it joins on, and an optional tab name. Also adds a channel into an
     existing tab (U3), or a feed tab (F4), and can put the channel in the miner (1.34). -->
<script lang="ts">
  import { orToast } from '../../lib/orToast';
  import Avatar from '../../components/Avatar.svelte';
  import Button from '../../components/Button.svelte';
  import Checkbox from '../../components/Checkbox.svelte';
  import Dialog from '../../components/Dialog.svelte';
  import type { ChannelInfo } from '../../ipc/bindings/ChannelInfo';
  import type { Tab } from '../../ipc/bindings/Tab';
  import type { TileShow } from '../../ipc/bindings/TileShow';
  import { minerIpc } from '../../ipc/miner';
  import { errorText } from '../../lib/errors';
  import { toast } from '../../lib/toast.svelte';
  import { accounts } from '../../lib/accounts.svelte';
  import { settings } from '../../lib/settings.svelte';
  import Select from '../../components/Select.svelte';
  import { FEED_CHOICES, feedSpec, sameFeed, type FeedChoice } from '../feeds/kinds';
  import AccountPicker from './AccountPicker.svelte';
  import ChannelPicker from './ChannelPicker.svelte';
  import { closeTabDialog, type TabDialogMode } from './dialog.svelte';
  import ShowPicker from './ShowPicker.svelte';
  import { addChannels, keeper } from './arrange';
  import { addedList, canAdd, tooMany } from './addSeveral';
  import IconButton from '../../components/IconButton.svelte';
  import { whoName } from '../../lib/who.svelte';
  import { newcomers } from './multiLayout';
  import { label, tabs, tiles } from './tabs.svelte';

  interface Props {
    mode: TabDialogMode;
    /** Shows a tab in the window, e.g. the one just added. */
    onopen: (id: string) => void;
  }

  let { mode, onopen }: Props = $props();

  // The dialog is recreated for each mode, so these read it once.
  // svelte-ignore state_referenced_locally
  const editing = mode.kind === 'edit' ? mode : null;
  // svelte-ignore state_referenced_locally
  const into = mode.kind === 'add' ? mode.into : undefined;
  // svelte-ignore state_referenced_locally
  const prefill = mode.kind === 'add' ? (mode.text ?? '') : '';
  const tab = editing ? tabs.tab(editing.tab) : into ? tabs.tab(into) : undefined;
  const tile = editing && tab ? tiles(tab).find((t) => t.id === editing.tile) : undefined;
  const fallbackAccount = accounts.current?.userId ?? null;

  let text = $state(tile?.channel.login ?? prefill);
  let picked = $state<ChannelInfo | null>(
    tile
      ? (tabs.live[tile.channel.id] ?? { ...tile.channel, avatar: null, offlineImage: null, stream: null })
      : null,
  );
  let show = $state<TileShow>({ ...(tile?.show ?? tabs.lastShow) });
  let account = $state<string | null>(tile ? tile.account : fallbackAccount);
  let anon = $state(tile ? tile.account === null : fallbackAccount === null);
  let alias = $state(editing ? (tab?.alias ?? '') : '');
  let busy = $state(false);
  /** V118-83 Into an open tab: the channels taken so far, on top of the one in the field. */
  let taken = $state<ChannelInfo[]>([]);
  const all = $derived(addedList(taken, picked));
  /** With several, ones already in the tab are left out and the tab's limit counts. */
  const there = $derived(into && all.length > 1 ? all.filter((c) => !newcomers([c], tab ? tiles(tab) : []).length) : []);
  const over = $derived(into && tab ? tooMany(tiles(tab).length, all.length, there.length) : '');
  const several = into
    ? {
        add: (c: ChannelInfo) => (taken = addedList(taken, c)),
        done: () => void submit(),
      }
    : undefined;
  /** F4 Making a feed tab instead of a channel tab. */
  let feedMode = $state(false);
  let feedKind = $state<FeedChoice>('mentions');
  let feedName = $state('');
  /** 1.34 */
  const canMine = accounts.list.some((a) => a.features.includes('miner'));
  const wasMined = !!tile && settings.v.miner.channels.some((c) => c.id === tile.channel.id);
  let mine = $state(wasMined);
  /** Adding a channel the miner has already. */
  const mined = $derived(!editing && !!picked && settings.v.miner.channels.some((c) => c.id === picked!.id));

  // Mined channels need an account.
  $effect(() => {
    if (mine && anon) anon = false;
  });

  /** Renaming a feed tab: only its name. */
  const renamingFeed = !!editing && !!tile?.feed;
  const title = renamingFeed ? 'Rename feed' : editing ? 'Edit tab' : into ? `Add channels to ${tab ? label(tab) : 'this tab'}` : 'Add a tab';
  const named = !into;

  /** Another tab that already shows this channel. v1.07 t1 Not while editing a tile that keeps
   *  its own channel: a split elsewhere with it isn't news then. */
  const existing = $derived(
    picked && picked.id !== tile?.channel.id
      ? tabs.list.find((t) => tiles(t).some((x) => x.channel.id === picked!.id && x.id !== tile?.id))
      : undefined,
  );

  /** The tab that already is this feed. */
  const haveFeed = $derived(
    feedMode ? tabs.list.find((t) => tiles(t).some((x) => sameFeed(x, feedSpec(feedKind, feedName)))) : undefined,
  );

  const ready = $derived(
    renamingFeed
      ? !busy
      : feedMode
        ? !haveFeed && !busy && (feedKind !== 'custom' || !!feedName.trim())
        : (into ? canAdd(all.length, there.length, over, text, !!picked) : !!picked) && (show.player || show.chat) && !busy,
  );

  /** V110-N12 A tab added with Enter: focus goes to its chat box, not back to the + button (a ring there). */
  let added = $state(false);
  function focusChat(login: string) {
    let tries = 0;
    const find = () => {
      const box = [...document.querySelectorAll<HTMLTextAreaElement>('textarea')].find(
        (t) => t.getAttribute('aria-label') === `Message #${login}` && t.offsetParent !== null && !t.disabled,
      );
      if (box) box.focus({ preventScroll: true });
      else if (++tries < 15) setTimeout(find, 60);
    };
    setTimeout(find, 60);
  }

  async function submit() {
    if (renamingFeed && tab) return void renameFeed(tab.id, tab.alias);
    if (feedMode) return void addFeed();
    if (into && tab && ready && all.length > 1) return void addSeveral(tab);
    // One taken from the list counts like one in the field.
    if (into && !picked && all.length) picked = all[0];
    if (!ready || !picked) return;
    busy = true;
    const channel = { id: picked.id, login: picked.login, name: picked.name };
    const who = anon ? null : (account ?? fallbackAccount);
    const name = alias.trim() || null;
    if (editing && tile && tab) {
      const changed =
        channel.id !== tile.channel.id ||
        show.player !== tile.show.player ||
        show.chat !== tile.show.chat ||
        who !== tile.account;
      if (changed) await tabs.apply({ op: 'edit', tile: tile.id, channel, show, account: who });
      if (name !== tab.alias) await tabs.apply({ op: 'rename', tab: tab.id, alias: name });
      if (wasMined && !mine) {
        void settings.patch('miner', { channels: settings.v.miner.channels.filter((c) => c.id !== tile.channel.id) });
      }
    } else {
      const keep = into && tab ? keeper(tab) : null;
      const id = await tabs.apply({ op: 'add', channel, show, account: who, alias: name, into: into ?? null });
      if (id) {
        await keep?.();
        onopen(id);
        added = true;
        if (show.chat) focusChat(channel.login);
      }
    }
    if (mine) orToast(minerIpc.add(channel), 'add it to the miner');
    busy = false;
    closeTabDialog();
  }

  /** V118-83 Several channels into the open tab, in one go. */
  async function addSeveral(to: Tab) {
    busy = true;
    const channels = all.map((c) => ({ id: c.id, login: c.login, name: c.name }));
    const added = await addChannels(to, channels, { ...show }, anon ? null : (account ?? fallbackAccount));
    if (added) {
      onopen(to.id);
      if (mine) for (const c of channels) if (!settings.v.miner.channels.some((x) => x.id === c.id)) orToast(minerIpc.add(c), 'add it to the miner');
    }
    busy = false;
    if (added) closeTabDialog();
  }

  async function renameFeed(id: string, was: string | null) {
    busy = true;
    const name = alias.trim() || null;
    try {
      if (name !== was) await tabs.apply({ op: 'rename', tab: id, alias: name });
      closeTabDialog();
    } catch (e) {
      toast.error(errorText(e));
    } finally {
      busy = false;
    }
  }

  async function addFeed() {
    if (!ready) return;
    busy = true;
    try {
      const { kind, name } = feedSpec(feedKind, feedName);
      const id = await tabs.apply({ op: 'addFeed', name, kind });
      if (id) onopen(id);
      closeTabDialog();
    } catch (e) {
      toast.error(errorText(e));
    } finally {
      busy = false;
    }
  }

  function goTo(id: string) {
    onopen(id);
    closeTabDialog();
  }
</script>

<Dialog title={feedMode ? 'Add a feed tab' : title} width={440} top restore={!added} onclose={closeTabDialog} onsubmit={submit}>
  {#if renamingFeed}
    <div class="form">
      <section>
        <span class="label">Tab name</span>
        <input class="field" maxlength="60" placeholder={tile?.feed ?? ''} bind:value={alias} />
      </section>
    </div>
  {:else if feedMode}
    <div class="form">
      <section>
        <Select label="Feed" width="100%" options={FEED_CHOICES} value={feedKind} onchange={(v) => (feedKind = v as FeedChoice)} />
        {#if feedKind === 'custom'}
          <input class="field" maxlength="40" placeholder="Feed name" aria-label="Feed name" bind:value={feedName} />
        {/if}
        <p class="note">{FEED_CHOICES.find((c) => c.value === feedKind)?.note}</p>
        {#if haveFeed}
          <p class="note">
            You have this feed already.
            <Button variant="link" small onclick={() => goTo(haveFeed.id)}>Go to it</Button>
          </p>
        {/if}
      </section>
    </div>
  {:else}
    <div class="form">
      <section>
        <span class="label">{into ? 'Channels' : 'Channel'}</span>
        {#if taken.length}
          <ul class="taken" aria-label="Channels to add">
            {#each taken as c (c.id)}
              <li>
                <Avatar src={c.avatar} name={c.name} size={20} />
                <span class="who">{whoName(c.login, c.name)}</span>
                <IconButton icon="x" label="Remove {whoName(c.login, c.name)}" size={13} onclick={() => (taken = taken.filter((x) => x.id !== c.id))} />
              </li>
            {/each}
          </ul>
        {/if}
        <ChannelPicker bind:text bind:picked onsubmit={submit} {several} />
        {#if over}<p class="note">{over}</p>{/if}
        {#if there.length}<p class="note">Already in this tab: {there.map((c) => whoName(c.login, c.name)).join(', ')}.</p>{/if}
        {#if existing}
          <p class="note">
            Already open in {label(existing)}.
            <Button variant="link" small onclick={() => goTo(existing.id)}>Go there</Button>
          </p>
        {/if}
      </section>

      <section>
        <span class="label">Show</span>
        <ShowPicker bind:show />
      </section>

      {#if canMine}
        <section>
          {#if mined}
            <p class="note">In the miner already.</p>
          {:else}
            <Checkbox label="Add to the miner" checked={mine} onchange={(v) => (mine = v)} />
            {#if mine}<p class="note">Goes at the bottom of the miner’s list. Mined channels need an account.</p>{/if}
          {/if}
        </section>
      {/if}

      <section>
        <span class="label">Account</span>
        <AccountPicker bind:account bind:anon noAnon={mine} />
      </section>

      {#if named}
        <section>
          <span class="label">Tab name</span>
          <input
            class="field"
            maxlength="60"
            placeholder={picked?.name ?? 'Channel name'}
            bind:value={alias}
          />
        </section>
      {/if}
      {#if !editing && !into}
        <p class="note">Or make a feed tab: mentions, live alerts, AutoMod or whispers in one list, no stream.</p>
        <Button hit variant="link" small onclick={() => (feedMode = true)}>Make a feed tab instead</Button>
      {/if}
    </div>
  {/if}

  {#snippet footer()}
    <Button variant="ghost" onclick={closeTabDialog}>Cancel</Button>
    <Button variant="primary" disabled={!ready} onclick={submit}>
      {editing ? 'Save' : into ? (all.length > 1 ? `Add ${all.length - there.length} ${all.length - there.length === 1 ? 'channel' : 'channels'}` : 'Add channel') : feedMode ? 'Add feed' : 'Add tab'}
    </Button>
  {/snippet}
</Dialog>

<style>
  .form {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  section {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .field {
    width: 100%;
  }
  .taken {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .taken li {
    display: flex;
    align-items: center;
    gap: 6px;
    max-width: 100%;
    padding: 2px 2px 2px 6px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--r-control);
    font-size: 0.82rem;
  }
  .who {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .note {
    margin: 2px 0 0;
    color: var(--muted);
    font-size: 0.82rem;
  }
</style>
