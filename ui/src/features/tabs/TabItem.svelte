<!-- One channel tab (1.10): name or alias (1.22), live dot (1.29), close button (1.25),
     lit by unread chat (U9), a small sound badge while it plays or is muted (V106-25; muting is in
     the right-click menu).
     Double click edits (1.18), middle click closes, drag reorders (U5).
     The tab is the whole cell of its row, up to the window's top edge (V101-19); the pill
     inside is what shows. A thin divider sits between two plain tabs (V101-11); in a side bar it spans the bar (V106-05). -->
<script lang="ts">
  import Icon from '../../components/Icon.svelte';
  import { tooltip } from '../../components/tooltip.svelte';
  import type { Tab } from '../../ipc/bindings/Tab';
  import { accounts } from '../../lib/accounts.svelte';
  import { formatNumber } from '../../lib/format';
  import { waitGone } from '../../lib/waitGone';
  import { settings } from '../../lib/settings.svelte';
  import { keyFocused } from '../player/focusOrigin';
  import { drag } from './drag.svelte';
  import { GROUP_COLORS } from './groupColors';
  import MentionCount from './MentionCount.svelte';
  import { soundTip } from './tabSound';
  import { label, tabs, tiles } from './tabs.svelte';
  import { watchedIn } from './watched';
  import { whoText } from '../../lib/who.svelte';

  interface Props {
    tab: Tab;
    active: boolean;
    selected: boolean;
    /** The one tab Tab reaches (roving tabindex): the shown tab, else the first. */
    stop?: boolean;
    vertical: boolean;
    /** Color of the tab's group, if any. */
    groupColor?: string;
    onselect: (e: MouseEvent) => void;
    onedit: () => void;
    onclose: () => void;
    onmenu: (e: MouseEvent) => void;
  }

  let { tab, active, selected, stop = false, vertical, groupColor, onselect, onedit, onclose, onmenu }: Props = $props();

  const name = $derived(label(tab));
  /** V114-32 The tab's own colour beats its group's: tint and underline. The highlight mark stays on the name. */
  const tint = $derived(tab.color ? GROUP_COLORS[tab.color].css : undefined);
  const underline = $derived(tint ?? groupColor);
  const live = $derived(tabs.liveState(tab));
  /** V114-34 The watched category a live tile of this tab is in. */
  const watched = $derived(
    watchedIn(
      settings.v.browse.watchedCategories,
      tiles(tab).map((t) => tabs.live[t.channel.id]?.stream?.game),
    ),
  );
  const unread = $derived(tabs.unreadState(tab));
  /** V108-N11 */
  const ruleColor = $derived(unread ? tabs.markColor(tab) : null);
  const mentions = $derived(unread === 'mention' ? tabs.mentionCount(tab) : 0);
  const popped = $derived(tabs.popped.has(tab.id));
  /** V102-15 Still playing while something else shows. */
  /** V106-25 What the sound badge shows. */
  const sound = $derived(tabs.sound(tab));
  const closeButton = $derived(settings.v.appearance.tabCloseButton);

  /** Drop marker while something is dragged over this tab. */
  const mark = $derived.by(() => {
    const t = drag.target;
    if (!drag.item || t?.kind !== 'tab' || t.id !== tab.id) return null;
    if (drag.item.kind !== 'tab') return 'into';
    if (drag.item.id === tab.id) return null;
    return t.after ? 'after' : 'before';
  });

  const tip = $derived.by(() => {
    const parts: string[] = [];
    let hint = '';
    for (const tile of tiles(tab)) {
      const stream = tabs.live[tile.channel.id]?.stream;
      if (stream) {
        const kind = stream.rerun ? 'Rerun' : 'Live';
        parts.push(`${whoText(tile.channel.login, tile.channel.name)} · ${kind} · ${formatNumber(stream.viewers)} watching`);
        hint ||= stream.game ? `${stream.title} · ${stream.game}` : stream.title;
      }
    }
    const first = tiles(tab)[0];
    const account = first?.account ? accounts.list.find((a) => a.userId === first.account) : undefined;
    const who = account ? `as ${account.displayName}` : 'anonymous';
    const label = parts.length ? parts.join(' · ') : `${name} · Offline`;
    const playing = soundTip(sound, sound !== 'silent' && tabs.muted.has(tab.id));
    // No tip while something is dragged: it would sit on the ghost.
    // V110-F67 The underline is unread chat (U9, V108-C08); say so.
    const news = unread === 'mention' ? ' · You were mentioned' : unread === 'message' ? ' · New messages' : '';
    const star = watched ? ` · Watching ${watched}` : '';
    return { label: `${label}${star}${playing}${news}`, hint: hint ? `${hint} (${who})` : who, when: () => !drag.item };
  });

  /** Arrows move between tabs (Up/Down in a vertical bar), Home and End jump, Space and Enter open. */
  function onkey(e: KeyboardEvent) {
    // V108-F57h Delete or Ctrl+W closes the focused tab the way its x does (confirm and undo apply);
    // focus moves to a neighbour so it never drops to the page.
    const closes = (e.key === 'Delete' && !e.ctrlKey && !e.altKey && !e.metaKey && !e.shiftKey) || (e.key.toLowerCase() === 'w' && e.ctrlKey && !e.altKey && !e.metaKey && !e.shiftKey);
    if (closes && e.target === e.currentTarget) {
      e.preventDefault();
      e.stopPropagation();
      const el = e.currentTarget as HTMLElement;
      const all = [...(el.closest('[data-tab-bar]')?.querySelectorAll<HTMLElement>('[role="tab"]') ?? [])];
      const at = all.indexOf(el);
      const near = all[at + 1] ?? all[at - 1];
      onclose();
      // V108-F59a The close can be async (confirm, undo); wait until the tab has really left the DOM.
      void waitGone(() => !el.isConnected).then((gone) => {
        const a = document.activeElement;
        if (!gone || (a && a !== document.body) || !near?.isConnected) return;
        near.focus();
      });
      return;
    }
    if (e.target !== e.currentTarget || e.ctrlKey || e.altKey || e.metaKey) return;
    if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      onselect(e as unknown as MouseEvent);
      return;
    }
    const prev = vertical ? 'ArrowUp' : 'ArrowLeft';
    const next = vertical ? 'ArrowDown' : 'ArrowRight';
    if (![prev, next, 'Home', 'End'].includes(e.key)) return;
    // V1061-04 rd-1 After a mouse click and with Shift held, the arrows go to the player.
    if (e.shiftKey || !keyFocused(e.currentTarget)) return;
    const all = [...(e.currentTarget as HTMLElement).closest('[data-tab-bar]')!.querySelectorAll<HTMLElement>('[role="tab"]')];
    const at = all.indexOf(e.currentTarget as HTMLElement);
    const to = e.key === 'Home' ? 0 : e.key === 'End' ? all.length - 1 : (at + (e.key === next ? 1 : -1) + all.length) % all.length;
    e.preventDefault();
    all[to]?.focus();
  }

  function onauxclick(e: MouseEvent) {
    if (e.button === 1) {
      e.preventDefault();
      onclose();
    }
  }
</script>

<div
  class="tab"
  class:active
  class:selected
  class:vertical
  class:grouped={!!underline}
  class:tinted={!!tint}
  class:pinned={!!tab.pinned}
  class:message={unread === 'message'}
  class:mention={unread === 'mention'}
  class:ruled={!!ruleColor}
  data-tab-id={tab.id}
  data-vertical={vertical ? '1' : undefined}
  data-mark={mark}
  style:--group={underline}
  style:--rule={ruleColor}
  role="tab"
  tabindex={stop ? 0 : -1}
  aria-selected={active}
  onclick={onselect}
  ondblclick={onedit}
  {onauxclick}
  onmousedown={(e) => e.button === 1 && e.preventDefault()}
  oncontextmenu={(e) => {
    e.preventDefault();
    onmenu(e);
  }}
  onkeydown={onkey}
  onpointerdown={(e) => drag.begin(e, { kind: 'tab', id: tab.id }, name)}
  use:tooltip={tip}
>
  <span class="pill">
    {#if sound !== 'silent'}
      <!-- V106-25 The badge takes the live dot's slot (decision 2026/10/18). -->
      <span class="slot" aria-hidden="true">
        <span class="snd {live ?? ''}" class:muted={sound === 'muted'}>
          <Icon name={sound === 'muted' ? 'volumeOff' : 'volume'} size={9} />
        </span>
      </span>
    {:else if live}<span class="dot {live}"></span>
    {:else if vertical}<!-- V108-F59g An empty slot, so names line up whether or not a dot shows. --><span class="slot" aria-hidden="true"></span>{/if}
    {#if watched}<span class="star" aria-hidden="true"><Icon name="starFilled" size={10} /></span>{/if}
    {#if tab.pinned}<span class="pin" aria-hidden="true"><Icon name="pinFilled" size={10} /></span>{/if}
    <span class="name">{name}</span>
    {#if tab.pinned}<span class="sr-only">, pinned</span>{/if}
    {#if watched}<span class="sr-only">, live in {watched}</span>{/if}
    <!-- V116-03 Over the corner in a row of tabs, so the tab keeps its width; inline in a side bar. -->
    {#if unread === 'mention'}<MentionCount count={mentions} corner={!vertical} />{/if}
    <!-- V106 a-5, s3-7 The badge is only a picture; screen readers hear it here. -->
    {#if sound !== 'silent' && tabs.muted.has(tab.id)}<span class="sr-only">, muted</span>{/if}
    {#if popped}<span class="popped"><Icon name="popout" size={12} /></span>{/if}
    {#if closeButton}
      <button
        class="x"
        tabindex="-1"
        aria-hidden="true"
        aria-label="Close {name}"
        onclick={(e) => {
          e.stopPropagation();
          onclose();
        }}
        onpointerdown={(e) => e.stopPropagation()}
      >
        <Icon name="x" size={12} />
      </button>
    {/if}
  </span>
</div>

<style>
  /* The cell fills its row: one row is as tall as the title bar, so it meets the top edge. */
  .tab {
    position: relative;
    display: flex;
    align-items: center;
    /* V108-F10 Tabs give way (down to a floor) before a row wraps, so the "+" stays on the row. */
    flex: 0 1 auto;
    min-width: min(88px, 100%);
    /* Never wider than the bar: in a narrow window the name ends in "…" instead of being cut. */
    max-width: min(200px, 100%);
    min-height: calc(var(--tab-h) + 2 * var(--row-g, 0px));
  }
  .tab.vertical {
    flex: none;
    width: 100%;
    min-width: 0;
    max-width: none;
    min-height: 0;
    height: var(--tab-h);
  }
  .pill {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--pill-gap, 6px);
    min-width: 0;
    height: var(--tab-h);
    padding: 0 var(--tab-pad);
    border-radius: var(--r-control);
    font-size: var(--tab-font);
    font-weight: 600;
    color: var(--muted);
    white-space: nowrap;
  }
  .vertical .pill {
    flex: 1;
  }
  /* V116-03 The mention badge sits in the row gap above the pill. */
  .pill {
    --corner-top: calc(-1 * var(--row-g, 0px));
  }
  /* V106-26 Only the name gives way; dot, speaker, icons and the close button keep their size. */
  .pill > :not(.name) {
    flex: none;
  }
  .tab:focus-visible {
    outline: none;
  }
  .tab:focus-visible .pill {
    outline: 2px solid var(--focus-ring);
    outline-offset: -2px;
  }
  /* V114-32 A light wash of the tab's colour; hover and the open tab take their own fill over it. */
  .tinted .pill {
    background: color-mix(in srgb, var(--group) 16%, transparent);
  }
  .tab:hover .pill {
    background: var(--surface-hover);
    color: var(--text);
  }
  .active .pill {
    background: var(--accent-dim);
    color: var(--accent-text);
  }
  /* U9 New messages brighten the name. V107-Mr A mention also underlines it (2 px, accent
     text so it reads on both themes) and puts the count after it. */
  .message .pill,
  .mention .pill {
    color: var(--text);
  }
  /* V108-C08 Unread chat without a mention gets the same bar in plain text color. */
  .message .name,
  .mention .name {
    text-decoration: underline 2px var(--text);
    text-decoration-skip-ink: none;
    text-underline-offset: 4px;
    /* The box clips at the padding edge: room for the underline, layout unchanged. */
    padding-bottom: 3px;
    margin-bottom: -3px;
  }
  .mention .name {
    text-decoration-color: var(--hl-mention);
  }
  /* V108-N11 The latest highlight rule's colour marks the tab (the bar, or the mention underline). */
  .ruled .name {
    text-decoration-color: var(--rule);
  }
  .selected:not(.active) .pill {
    background: var(--surface-hover);
    box-shadow: inset 0 0 0 1px var(--border-strong);
  }
  /* V101-11 In the 2px gap before the tab. The bar clips the one at a row's start. The
     tab before is another instance, hence global. */
  :global(.tab) + .tab::before {
    content: '';
    position: absolute;
    top: 50%;
    left: calc(-0.5 * var(--tab-gap, 2px) - 0.5px);
    width: 1px;
    height: calc(var(--tab-h) * 0.5);
    translate: 0 -50%;
    background: var(--border-strong);
    pointer-events: none;
  }
  /* V106-05 In a side bar: a line across the whole bar, padding included. V106 a-7 On a whole
     px (-1px, not -1.5px): a half px landed between device pixels at 150 %. V106 ra-5 A border,
     not a 1px fill: the browser snaps border widths to whole device pixels, so at 125/150 % zoom
     every line is the same 1 device px (a fill came out 2 or 3). */
  :global(.tab.vertical) + .tab.vertical::before {
    top: -1px;
    left: calc(-1 * var(--bar-pad, 6px));
    right: calc(-1 * var(--bar-pad, 6px));
    width: auto;
    height: 0;
    translate: none;
    background: none;
    border-top: 1px solid var(--border);
  }
  .tab:is(.active, .selected)::before,
  :global(.tab:is(.active, .selected)) + .tab::before,
  .tab:not(.vertical):hover::before,
  :global(.tab:not(.vertical):hover) + .tab::before {
    opacity: 0;
  }
  .grouped .pill::after {
    content: '';
    position: absolute;
    left: min(6px, var(--tab-pad));
    right: min(6px, var(--tab-pad));
    bottom: 1px;
    height: 2px;
    border-radius: var(--r-hair);
    background: var(--group);
  }
  /* Side lists keep the same underline: no coloured bar down the left edge. */
  .vertical.grouped .pill::after {
    bottom: 0;
    height: 1px;
  }
  /* V114-34 A star for a live channel in a watched category; yellow reads on both themes. */
  .star {
    display: flex;
    margin-right: -2px;
    color: var(--yellow);
  }
  /* V114-31 */
  .pin {
    display: flex;
    margin-right: -2px;
    color: var(--dim);
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  /* 1.29 Glowing, not pulsing. */
  .dot {
    width: 7px;
    height: 7px;
    flex: none;
    border-radius: 50%;
  }
  .dot.live {
    background: var(--live);
    box-shadow: 0 0 6px 1px color-mix(in srgb, var(--live) 75%, transparent);
  }
  .dot.rerun {
    background: var(--yellow);
    box-shadow: 0 0 6px 1px color-mix(in srgb, var(--yellow) 60%, transparent);
  }
  /* V106-25 Sound badge (decision 2026/10/18): it replaces the live dot. Its slot is the dot's
     7 px, so the width never changes; the 12 px chip spills 2.5 px into the padding and the gap,
     never onto the name or past the pill. Info only (muting is in the menu). Red while live,
     yellow edge on a rerun, else a neutral chip with a hairline; crossed and brighter while the
     tab is muted (or held with every player muted, V102-15). */
  .slot {
    position: relative;
    width: 7px;
    height: 7px;
  }
  .snd {
    position: absolute;
    top: 50%;
    left: 50%;
    translate: -50% -50%;
    display: grid;
    place-items: center;
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: var(--elevated);
    box-shadow: 0 0 0 1px var(--border);
    color: var(--muted);
    pointer-events: none;
    animation: snd-in var(--fast) var(--ease, ease-out);
  }
  /* Thin icon strokes would vanish at 9 px. */
  .snd :global(svg) {
    stroke-width: 2.6;
  }
  .snd.muted {
    color: var(--text);
  }
  .snd.live {
    background: var(--live);
    box-shadow: 0 0 5px color-mix(in srgb, var(--live) 60%, transparent);
    color: var(--on-solid);
  }
  .snd.rerun {
    box-shadow: 0 0 0 1px var(--yellow);
    color: var(--yellow);
  }
  @keyframes snd-in {
    from {
      opacity: 0;
      scale: 0.6;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .snd {
      animation: none;
    }
  }
  .popped {
    display: flex;
    color: var(--dim);
  }
  .x {
    position: relative;
    display: grid;
    place-items: center;
    width: var(--x-size, 18px);
    height: var(--x-size, 18px);
    margin-right: var(--x-pull, -4px);
    padding: 0;
    background: none;
    border: 0;
    border-radius: var(--r-inner-3);
    color: var(--dim);
  }
  .x:hover {
    background: var(--surface);
    color: var(--text);
  }
  /* 28 px to hit, 18 px to see. */
  .x::after {
    content: '';
    position: absolute;
    inset: -5px;
  }
  /* Drop marks sit just inside the pill, so a row's first tab shows one too. */
  [data-mark='before'] .pill::before,
  [data-mark='after'] .pill::before {
    content: '';
    position: absolute;
    top: 3px;
    bottom: 3px;
    width: 2px;
    border-radius: var(--r-hair);
    /* V106 s2-3 Accent text is kept readable on the page; the fill can be near the page color. */
    background: var(--accent-text);
  }
  [data-mark='before'] .pill::before {
    left: 0;
  }
  [data-mark='after'] .pill::before {
    right: 0;
  }
  /* V106-05 In a side bar the mark is a full-width line in the gap. */
  .vertical[data-mark='before'] .pill::before,
  .vertical[data-mark='after'] .pill::before {
    content: none;
  }
  .vertical:is([data-mark='before'], [data-mark='after'])::after {
    content: '';
    position: absolute;
    left: calc(-1 * var(--bar-pad, 6px));
    right: calc(-1 * var(--bar-pad, 6px));
    height: 2px;
    border-radius: var(--r-hair);
    background: var(--accent-text);
    pointer-events: none;
  }
  .vertical[data-mark='before']::after {
    top: -2px;
  }
  .vertical[data-mark='after']::after {
    bottom: -2px;
  }
  [data-mark='into'] .pill {
    box-shadow: inset 0 0 0 2px var(--accent-border);
  }
  /* Forced colours: the open tab is a Highlight block; a picked one gets a ring. */
  @media (forced-colors: active) {
    .dot.live,
    .dot.rerun,
    .snd.live,
    .snd.rerun {
      forced-color-adjust: none;
    }
    .active .pill {
      background: Highlight;
      color: HighlightText;
      forced-color-adjust: none;
    }
    /* V108-F58 C2 The name takes the block's text colour, never a box of its own. */
    .active .name {
      background: transparent;
      color: HighlightText;
      text-decoration-color: HighlightText;
    }
    .active .x {
      color: HighlightText;
    }
    .selected:not(.active) .pill {
      box-shadow: none;
      outline: 1px solid ButtonText;
    }
  }
  :global([data-corners='rounded']) .vertical .pill {
    border-radius: var(--r-inner);
    margin-inline: max(0px, 4px - var(--bar-pad));
    padding-inline: calc(var(--tab-pad) - max(0px, 4px - var(--bar-pad)));
  }
</style>
