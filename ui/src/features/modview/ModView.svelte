<!-- 1.46 The moderator view for a channel the account mods, laid out by the user (1.53):
     V103-06 the shared panel layout (`PanelLayout`), unlocked to drag panels onto a side of
     another and to resize them, locked for neither; closed panels wait in the corner. One
     layout for every channel, in the `modview` settings. Opened from the shield (1.46),
     poppable out (1.47). The chat panel (V102-22) is a view on the room the tab already has
     open, as the moderating account; with no tab on that channel it joins while it shows.
     V102-26 Inside a tab it has a close button. V103-07 The stream panel, closed at first,
     shows the tab's own player when the view sits in that tab, else a player of its own.
     V103-15 Mod actions have their own panel next to the activity. V103-22 One chat per
     channel: its chat follows the channel's regular chat, out while that shows (in the
     tab or another window), in as a whole column while it doesn't; brought back or closed
     by hand, it stays so until "Reset layout". V107-R29 Closed panels sit as icons under the
     layout, each opening a quick menu; any panel pops out into its own window and docks back
     when that closes. V107-R43 Reward requests, closed at first. V114-07 Shield Mode only in
     the ⋯ menu, with a confirm box; its on state is a chip by the title. V114-10/11/12
     Suspicious users, banned users and mods in chat, closed at first. -->
<script lang="ts">
  import { untrack } from 'svelte';

  import IconButton from '../../components/IconButton.svelte';
  import { openMenu } from '../../components/menu.svelte';
  import { grabFrom, type PanelCtl } from '../../components/panel';
  import PanelLayout from '../../components/PanelLayout.svelte';
  import Button from '../../components/Button.svelte';
  import {
    asPatch,
    type Box,
    chatShows,
    type Edge,
    extend,
    fitTree,
    has,
    leaf,
    minOf,
    move,
    type Node,
    prune,
    remove,
    restore,
    setSizes,
    split,
    stacked,
    withChat,
  } from '../../lib/panels';
  import { settings } from '../../lib/settings.svelte';
  import { toast } from '../../lib/toast.svelte';
  import { chatShown } from '../chat/shown.svelte';
  import { ModBoard } from './board.svelte';
  import ModPanelBody from './ModPanelBody.svelte';
  import { INFO, isModPanel, type ModPanelId as Id } from './panelInfo';
  import { modPopouts } from './popouts.svelte';
  import { entriesOf, keepOut, mineOut, poppedKey, settle, shownTree } from './popped';
  import { ShieldState } from './shield.svelte';
  import ShieldChip from './ShieldChip.svelte';
  import ShieldConfirm from './ShieldConfirm.svelte';

  interface Props {
    /** The channel login; `account` mods it. */
    login: string;
    account: string;
    /** In the main window (V102-16) and in a tab (V102-26). */
    onpopout?: () => void;
    /** In a tab (V102-26). */
    onclose?: () => void;
    /** V103-07 In a tab whose tile plays the stream: that tile, to show its player. */
    host?: string | null;
    /** V103-05 In an unlocked tab: drags the mod view by its header. */
    ongrab?: (e: PointerEvent) => void;
    /** V103-22 In a tab: the tab's own chat shows (in the tile or its own window). */
    chatNear?: boolean;
  }

  let { login, account, onpopout, onclose, host = null, ongrab, chatNear = false }: Props = $props();

  /** Page order; never changes, so the chat and the stream never restart. */
  const ORDER: Id[] = ['stream', 'chat', 'activity', 'actions', 'automod', 'unban', 'chatters', 'mass', 'terms', 'rewards', 'poll', 'prediction', 'watched', 'banned', 'mods'];
  /** Where every panel sits by default; a closed one comes back here. */
  const FULL: Node = split(
    'row',
    [
      split('column', [leaf('stream'), leaf('chat')], [0.4, 0.6]),
      // V110-N13 Poll and Prediction start closed, under the mod actions.
      split('column', [leaf('activity'), leaf('actions'), leaf('terms'), leaf('poll'), leaf('prediction')], [0.28, 0.32, 0.2, 0.1, 0.1]),
      // V114-10/11/12 Closed at first, with the queues.
      split(
        'column',
        [leaf('automod'), leaf('unban'), leaf('rewards'), leaf('chatters'), leaf('mass'), leaf('watched'), leaf('banned'), leaf('mods')],
        [0.17, 0.21, 0.18, 0.24, 0.2, 0.1, 0.1, 0.1],
      ),
    ],
    [0.34, 0.33, 0.33],
  );
  /** V103-07 Closed until asked for. */
  const START_CLOSED: string[] = ['stream', 'terms', 'rewards', 'poll', 'prediction', 'watched', 'banned', 'mods'];
  /** V103-22 The chat's column in `FULL`, kept when it opens as the only chat. */
  const CHAT_SHARE = 0.34;
  const GAP = 8;
  const PAD = 8;
  const min = (id: string) => (isModPanel(id) ? INFO[id].min : { w: 200, h: 110 });

  // svelte-ignore state_referenced_locally
  const data = new ModBoard(() => login, () => account);
  // svelte-ignore state_referenced_locally
  const shield = new ShieldState(() => login, () => account);

  const mv = $derived(settings.v.modview);
  const locked = $derived(mv.locked);
  /** The arrangement; before V103-06 only which widgets were removed was kept. */
  const stored = $derived<Node | null>(
    mv.layout ?? prune(FULL, (id) => !START_CLOSED.includes(id) && !mv.hidden.includes(id)),
  );

  // V103-22 One chat per channel: the chat follows the channel's regular chat, the tab's own
  // right away, other windows' as Rust tells (`chatShown`). Kept by hand, it stays so.
  $effect(() => chatShown.start());
  const kept = $derived(mv.chatKept ?? null);
  const regular = $derived(chatNear ? true : chatShown.elsewhere(login));
  const tree = $derived(withChat(stored, 'chat', chatShows(kept, regular), 'left', CHAT_SHARE));

  // V107-R29 Panels in a window of their own don't show here; closing it puts them back
  // where they came from: their exact place in the layout (`mv.popped`), else the closed
  // row. `going`: asked to pop out, its window not heard of yet. V107-Mg Per channel: the
  // shared layout keeps them, so other channels' views still show them.
  $effect(() => modPopouts.start());
  let going = $state.raw<Set<string>>(new Set());
  const out = $derived(new Set([...modPopouts.of(login), ...going]));
  $effect(() => {
    const now = modPopouts.of(login);
    if ([...going].some((id) => now.has(id))) going = new Set([...going].filter((id) => !now.has(id)));
  });
  const view = $derived(shownTree(tree, out));
  const sent = new Set<string>();
  $effect(() => {
    if (!modPopouts.ready) return;
    const popped = mv.popped ?? {};
    // Sent already: kept in the local copy until Rust answers (`forget`).
    for (const k of sent) if (!(k in popped)) sent.delete(k);
    const wait = new Set([...going].map((id) => poppedKey(login, id)).concat([...sent]));
    const { tree: t, drop } = settle(untrack(() => tree), popped, modPopouts.routes, wait);
    for (const k of drop) sent.add(k);
    if (!t && !drop.length) return;
    void settings.patch('modview', {
      ...(t ? { layout: asPatch(t) as never } : {}),
      ...(drop.length ? { popped: Object.fromEntries(drop.map((k) => [k, null])) as never } : {}),
    });
  });
  const closed = $derived(
    ORDER.filter((id) => !has(tree, id) && !out.has(id)).map((id) => ({ id, ...INFO[id] })),
  );

  // Fitted to the room: the panels' least sizes kept; too narrow for the layout, one
  // column that scrolls (as the old grid did), which can't be moved or resized.
  let box = $state<Box>({ w: 0, h: 0 });
  const narrow = $derived(
    view !== null && box.w > 0 && minOf(view, (id) => ({ w: min(id).w + GAP, h: 0 })).w - GAP + 2 * PAD > box.w,
  );
  const fitted = $derived.by(() => {
    if (!view || box.w <= 0 || box.h <= 0) return null;
    if (narrow) return stacked(view, box.w, (id) => (isModPanel(id) ? INFO[id].tall : 240), GAP, PAD);
    return fitTree(view, box, { min, gap: GAP, pad: PAD });
  });

  /** What shows is saved. `chat`: the chat brought back or closed by hand (V103-22). */
  function save(next: Node | null, chat?: boolean) {
    // V107-Mg With this channel's pop-outs back in: the layout is every channel's.
    const full = keepOut(next, mineOut(tree, out), tree);
    if (!full) return;
    void settings.patch('modview', { layout: asPatch(full) as never, ...(chat === undefined ? {} : { chatKept: chat }) });
  }

  /** Drops `keys` from `mv.popped`, answered first: a dropped key stays in the local copy
   *  until Rust answers, and with the panel gone from the layout it would be put back. */
  const forget = (keys: string[]) =>
    keys.length ? settings.patch('modview', { popped: Object.fromEntries(keys.map((k) => [k, null])) as never }) : Promise.resolve();

  /** V107-Mg Closed here is closed for every channel: its pop-outs elsewhere go to the
   *  closed row when their windows close. */
  function close(id: string) {
    const next = remove(view, id);
    void forget(entriesOf(mv.popped ?? {}, id)).then(() => save(next, id === 'chat' ? false : undefined));
  }

  function drop(panel: string, target: string | null, edge: Edge) {
    // From the corner it's brought back by hand.
    save(move(view, panel, target, edge), panel === 'chat' && !has(tree, 'chat') ? true : undefined);
  }

  /** V103-22 The chat comes back as a whole column, as it opens by itself. */
  function bring(id: string) {
    if (id === 'chat') save(extend(view, 'chat', 'left', CHAT_SHARE), true);
    else save(restore(view, id, FULL));
  }

  /** V107-R29 Into its own window. Out of the layout, the layout as it was is kept to put
   *  it back exactly; from the closed row it just stays closed. The chat stays in the
   *  layout, hidden, as it follows its own rule (V103-22). V107-Mg Only this channel's view
   *  leaves it out; the shared layout keeps it. */
  function popOut(id: string) {
    if (!isModPanel(id)) return;
    const from = id !== 'chat' && has(tree, id) ? tree : null;
    going = new Set([...going, id]);
    void modPopouts.open(login, id, INFO[id].title).then(async (ok) => {
      if (ok && from) {
        // Its window is known first, so the entry isn't dropped as closed.
        await modPopouts.refresh();
        await settings.patch('modview', { popped: { [poppedKey(login, id)]: from } as never });
      }
      going = new Set([...going].filter((g) => g !== id));
    });
  }

  function resize(path: number[], sizes: number[]) {
    if (view && !narrow) save(setSizes(view, path, sizes));
  }

  function even(path: number[]) {
    if (!view || narrow) return;
    const s = path.reduce<Node | null>((n, i) => (n && 'dir' in n ? n.parts[i] : null), view);
    if (s && 'dir' in s) save(setSizes(view, path, s.parts.map(() => 1)));
  }

  function resetLayout() {
    void forget(Object.keys(mv.popped ?? {})).then(() =>
      settings.patch('modview', { order: [], hidden: [], layout: null as never, chatKept: null as never }),
    );
    toast.success('Mod view layout reset.');
  }
</script>

{#snippet panel(id: string, _ctl: PanelCtl)}
  <ModPanelBody {id} {login} {account} {data} {host} />
{/snippet}

{#snippet quick(id: string)}
  <ModPanelBody {id} {login} {account} {data} />
{/snippet}

<div class="modview">
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <header onpointerdown={grabFrom(ongrab)} class:grab={!!ongrab}>
    <!-- V107-R46 The hint sits on the title's baseline. -->
    <div class="name">
      <h2>Mod view · {login}</h2>
      {#if shield.on}<ShieldChip by={shield.by} />{/if}
      {#if !locked}<span class="hint">Drag panels by their title.</span>{/if}
    </div>
    {#if data.problem}
      <span class="hint bad">{data.problem}</span>
      <Button small variant="link" onclick={() => data.retry++}>Retry</Button>
    {/if}
    <div class="spacer"></div>
    {#if mv.layout || mv.hidden.length || mv.chatKept != null}
      <Button hit small variant="link" onclick={resetLayout}>Reset layout</Button>
    {/if}
    <IconButton
      icon="more"
      label="More"
      size={15}
      onclick={(e) => openMenu(e.currentTarget as Element, [shield.item()], 'end')}
    />
    <IconButton
      icon={locked ? 'lock' : 'lockOpen'}
      label={locked ? 'Unlock layout' : 'Lock layout'}
      hint={locked ? 'Move, resize and close panels.' : 'Stops panels from moving when you drag by accident.'}
      size={15}
      onclick={() => void settings.patch('modview', { locked: !locked })}
    />
    {#if onpopout}
      <IconButton icon="popout" label="Pop out" hint="Open the mod view in its own window." size={15} onclick={onpopout} />
    {/if}
    {#if onclose}
      <IconButton icon="x" label="Close mod view" size={15} onclick={onclose} />
    {/if}
  </header>

  <PanelLayout
    key="modview-{login}-{host ?? 'own'}"
    shown={fitted?.tree ?? null}
    size={fitted?.box ?? null}
    order={ORDER}
    {panel}
    unlocked={!locked}
    resizable={!locked && !narrow}
    gap={GAP}
    pad={PAD}
    bind:box
    {min}
    label={(id) => (isModPanel(id) ? INFO[id].title : id)}
    tray={closed}
    empty="Every panel is closed."
    onresize={resize}
    onreset={(path) => even(path)}
    ondrop={drop}
    onclose={close}
    onrestore={bring}
    onpopout={popOut}
    {quick}
  />
</div>

{#if shield.asking}
  <ShieldConfirm onyes={() => shield.confirm()} onno={() => (shield.asking = false)} />
{/if}

<style>
  .modview {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    background: var(--page);
  }
  header {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 12px;
    border-bottom: 1px solid var(--border);
  }
  header.grab {
    cursor: grab;
  }
  .name {
    display: flex;
    align-items: baseline;
    gap: 8px;
    min-width: 0;
  }
  /* V107-N3c A narrow window cuts a long channel name short instead of running it under
     the buttons. */
  h2 {
    /* Never squeezed while the hint has room; then as wide as the row. */
    flex: none;
    max-width: 100%;
    margin: 0;
    overflow: hidden;
    font-size: 0.95rem;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  /* The hint gives up its room before the channel's name does. */
  .name .hint {
    flex: 0 1 auto;
    min-width: 0;
  }
  .hint {
    overflow: hidden;
    color: var(--muted);
    font-size: 0.75rem;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .bad {
    color: var(--red);
  }
  .spacer {
    flex: 1;
  }
</style>
