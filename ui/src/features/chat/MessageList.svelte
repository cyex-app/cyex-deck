<!-- Scrolling message list (1.8). Follows new messages while at the bottom, sliding them
     in when set (V103-12); pauses on hover or while the pause key is held alone (C5, V108-C04);
     keeps its bottom when the message box grows (V108-C05); marks where you stopped reading
     (C5); a dated line where chat crosses midnight (C25); a line picked with the keyboard (F54).
     Clicks and tooltips are delegated here instead of being set on every line. -->
<script lang="ts">
  import { onDestroy, onMount, setContext, tick, untrack } from 'svelte';
  import { onShown } from '../../lib/awake';
  import { READER_MS, readout } from './readerMode';

  import Icon from '../../components/Icon.svelte';
  import { menu, openMenu as showMenu, type MenuEntry } from '../../components/menu.svelte';
  import { hideTip } from '../../components/tooltip.svelte';
  import type { ChatMessage } from '../../ipc/bindings/ChatMessage';
  import type { Act } from '../../ipc/bindings/Act';
  import type { LinkTarget } from '../../ipc/bindings/LinkTarget';
  import type { UiAction } from '../../ipc/bindings/UiAction';
  import { chatIpc } from '../../ipc/chat';
  import { chatxIpc } from '../../ipc/chatx';
  import { pluginsIpc } from '../../ipc/plugins';
  import { windowsIpc } from '../../ipc/windows';
  import { formatDate, formatNumber } from '../../lib/format';
  import { composing } from '../../lib/keys';
  import { pillIn, reduced } from '../../lib/motion';
  import { settings } from '../../lib/settings.svelte';
  import { glidingToEnd, stopScroll } from '../../lib/smoothScroll';
  import { at as slideAt, keyframes, type Slide, start as slideFrom } from './slide';
  import { slideMs, stepShare } from './jumpSlide';
  import { streamer } from '../../lib/streamer.svelte';
  import { toast } from '../../lib/toast.svelte';
  import EmoteCard from '../emotes/EmoteCard.svelte';
  import type { CardTarget } from '../emotes/emotes';
  import { emotesIpc } from '../../ipc/emotes';
  import { modSlots, type LineMod } from '../modview/lineMod';
  import { mods, timeouts } from '../modview/moderation.svelte';
  import { pinItems } from '../modview/modEntries';
  import { MESSAGE_DEF, type MessageCtx } from '../../components/menus/defs/message';
  import { menuEntries } from '../../components/menus/use';
  import { logsMessageUrl } from './logsLink';
  import { hideUser } from './undo';
  import { readData } from './readData';
  import { may, whose, type Act as ModAct } from '../modview/may';
  import { onModTarget } from '../modview/lineMod';
  import { standingOf } from '../modview/standing';
  import { standings } from '../modview/standings.svelte';
  import { lineKind, pluginItems } from '../plugins/pluginMenus';
  import { plugins } from '../plugins/plugins.svelte';
  import { jumpInLogs, openInLogs } from './inLogs';
  import { centreShift, holding } from './jumpHold';
  import { HOVER_OWNER } from './hoverOwner';
  import { pick as pickHot } from './hover.svelte';
  import { lineKey, lineLabel, revealDelta, shiftReply, stepLine } from './lineSelect';
  import { ChatScroll } from './chatScroll.svelte';
  import { editable, MODIFIERS, pauseHeld } from './pauseKey';
  import { nameMenu } from './nameMenu';
  import { actionFor, defaultTimeout, triggerOf } from './nameClick';
  import ScrollMarks from './ScrollMarks.svelte';
  import { threadRoute } from './thread';
  import Line from './Line.svelte';
  import DateRow from '../../components/DateRow.svelte';
  import BlockPhraseBox from './BlockPhraseBox.svelte';
  import WarnBox from './WarnBox.svelte';
  import { runEntry, toItems, userMenus } from './menus.svelte';
  import { copyTextAt } from './copyText';
  import { emoteMenu, enterClicks, lineTips, notEmote, openPart, PARTS, type LineHost } from './lineEvents';
  import { fullMessage } from './fullMessage';
  import { plainText } from './text';
  import { readMarks, type ChatRoom } from './room.svelte';
  import { stripes } from './stripes';
  import { dayStarts as findDayStarts } from './dayStarts';
  import { whispers } from '../whispers/whispers.svelte';
  import { errorText } from '../../lib/errors';
  import { modIpc } from '../../ipc/moderation';
  import { copy } from '../../lib/clipboard';
  import { scrollWithin } from '../../lib/scrollWithin';
  import { chatAsleep, chatKept } from './chatKept';
  import { linuxWindow, WINDOW } from './lineWindow';
  import { platform } from '../../lib/platform';
  import { step as note } from '../../lib/steps';

  interface Props {
    room: ChatRoom;
    /** Where the last-read line sits is kept under this key while the view is closed. */
    readKey?: string;
    canReply: boolean;
    /** V110-C01 Whether the box can send right now (not locked, banned or read-only). */
    canSend?: () => boolean;
    onreply: (id: string) => void;
    /** Twitch clips and VODs open in the app (1.19, 1.20, P7) instead of the browser. */
    onlink?: (target: LinkTarget) => void;
    /** Puts `@login` in the message box. */
    onmention?: (login: string) => void;
    /** M10 Puts text in the message box, for a warning's reason. */
    onprefill?: (text: string) => void;
    /** S7 Puts text at the caret in the message box. */
    oninsert?: (text: string) => void;
    /** A command asked the window to do something (search, pop out). */
    onaction?: (a: UiAction) => void;
    /** V108-F54 The keyboard selection ended without an action: focus goes back to the box. */
    onleave?: () => void;
    /** V111-59 The message box's text, for a menu entry's `$(input-text)`. */
    inputText?: () => string;
    /** V109-C01 The id of the thread this list shows (the thread window): a reply row jumps in the list instead of opening it, and replies to the first line don't repeat it. */
    thread?: string;
  }

  let { room, readKey, canReply, canSend, onreply, onlink, onmention, onprefill, oninsert, onaction, onleave, inputText, thread }: Props = $props();
  const hideFor = $derived(thread && room.messages.some((x) => x.id === thread) ? thread : undefined);

  const c = $derived(settings.v.chat);
  /** 1.57 Only where this account moderates: the pin button and mod mode (V101-33/34). */
  const caps = $derived(mods.caps(room.account, room.login));
  const lineMod = $derived<LineMod | null>(
    caps
      ? {
          me: room.account,
          caps,
          inline: mods.modMode(room.login),
          slots: modSlots(c.modButtons),
        }
      : null,
  );

  /** V113-35 Folded away in its tile: loaded, not drawn. Nothing is measured or scrolled meanwhile. */
  const kept = chatKept();
  /** V114-M52 Its tab is out of sight: lines go in, nothing is measured or scrolled until it shows. */
  const asleep = chatAsleep();
  const away = () => kept() || asleep();
  /** Set while kept: the first run after it shows again jumps to the newest line without a slide. */
  let wasKept = false;
  /** V114-M52 Set while asleep: the first run after it shows again goes where it was, at the newest line if it followed. */
  let wasAsleep = false;
  let list = $state<HTMLElement>();
  /** V110-C55 The scrollbar's ticks. */
  let marks = $state<ReturnType<typeof ScrollMarks>>();
  /** The lines inside `list`; V103-12 slides move this. */
  let lines = $state<HTMLElement>();
  // svelte-ignore state_referenced_locally
  let lastRead = $state<string | null>((readKey && readMarks.get(readKey)) || null);
  /** A menu opened from this list keeps it still until it closes. */
  let menuHere = $state(false);

  /** V107-R15 Following, pauses and the drawn window (chatScroll.svelte.ts); this is its DOM side. */
  const pauseOpts = () => ({ pauseOnHover: c.pauseOnHover, pauseStillTenths: c.pauseStillTenths });
  /** V118-24 WebKitGTK draws only what the list can show, and nothing new while its tab is out of sight. */
  const linux = platform.os === 'linux';
  let tall = $state(0);
  const scroll = new ChatScroll(
    {
      window: linux ? () => (c.deleted === 'hidden' ? WINDOW : linuxWindow(tall)) : undefined,
      lines: () => shown,
      messages: () => room.messages,
      dropped: () => room.dropped,
      above: () => room.above,
      onshrink: () => void tick().then(() => following && !paused && toBottom()),
    },
    untrack(pauseOpts),
  );
  onDestroy(() => scroll.dispose());
  // V110-U6 Shown again: the drawn window shrinks on the first frame, not 1,5 s later.
  onMount(() => {
    let frame = 0;
    const stop = onShown((hidden) => {
      cancelAnimationFrame(frame);
      if (hidden) return scroll.hidden();
      frame = requestAnimationFrame(() => scroll.shown());
    });
    return () => {
      stop();
      cancelAnimationFrame(frame);
    };
  });
  // Only the inputs are tracked: what the calls read inside ChatScroll stays out (V107-LH).
  $effect(() => {
    const opts = pauseOpts();
    untrack(() => scroll.configure(opts));
  });
  $effect(() => {
    const open = menuHere && menu.open;
    untrack(() => scroll.menu(open));
  });
  /** Stays true while the user wants new messages in view. Scrolling up ends it. */
  const following = $derived(scroll.following);
  const paused = $derived(scroll.paused);

  function openMenu(e: MouseEvent, items: MenuEntry[]) {
    menuHere = true;
    showMenu(e, items);
  }

  $effect(() => {
    if (!menu.open) menuHere = false;
  });
  /** Messages that came in since the list stopped following (pause or scroll up). */
  const fresh = $derived(scroll.fresh);
  /** V110-A-idea */
  const cut = $derived(scroll.cut);

  /** V103-12 A line and where it showed, to slide the lines in from. */
  type Mark = { el: Element; top: number };
  /** Where the newest line showed before new ones were put in. */
  let before: Mark | null = null;
  /** The slide playing, and V116-34 its spring (offset and velocity) to carry on from. */
  let slide: Animation | null = null;
  let spring: Slide | null = null;

  $effect.pre(() => {
    void room.messages;
    untrack(() => (before = c.smoothNewMessages && following && !paused && !away() ? mark() : null));
  });

  /** v1.07 t1 Paused only counts once the list was put at the newest line: a chat that opens
   *  under a resting mouse (Ctrl+Tab, the switcher) would stay at its oldest line. */
  const sticks = $derived(scroll.sticks);

  // Follow new messages unless paused or scrolled up. Also catches up after a pause.
  $effect(() => {
    void room.messages;
    const follow = sticks;
    // A pause that ends (or starts) before the first placement runs it again too.
    void (following && paused);
    // V113-35 Kept out of sight: the lines go in, nothing is read back until it shows again.
    if (kept()) {
      wasKept = true;
      before = null;
      return;
    }
    if (asleep()) {
      wasAsleep = true;
      before = null;
      return;
    }
    void tick().then(() => {
      const back = wasKept;
      const woke = wasAsleep;
      wasKept = false;
      wasAsleep = false;
      // Shown again: at the newest line, whatever it was scrolled to before.
      if (back && !follow) scroll.toNewest();
      else if (!follow) return measure();
      const at = back || woke ? null : (before ?? (c.smoothNewMessages ? mark() : null));
      before = null;
      toBottom();
      if (scrolls()) scroll.landed();
      // V116-34 By how far the lines really moved: with the drawn window full, lines in at the
      // bottom and out at the top leave scrollTop where it was. Nothing moved (a filtered
      // line): a playing slide goes on.
      if (at) glide(at);
      watchNewest();
    });
  });

  // New lines get their real height a frame late (content-visibility), so a line that
  // wraps grows after the jump down without a scroll event. Snap back down then; a slide
  // that's playing takes the growth along for the rest of its time.
  const grown = new ResizeObserver(() => {
    if (!following || paused || !list || away()) return;
    note('grown', list.scrollHeight - list.clientHeight - list.scrollTop);
    // V116-34 Growth slides in too (on the playing slide's spring), instead of jumping.
    const at = c.smoothNewMessages ? mark() : null;
    toBottom();
    if (at) glide(at);
  });
  onDestroy(() => grown.disconnect());

  function watchNewest() {
    grown.disconnect();
    let el = lines?.lastElementChild;
    for (let i = 0; el && i < 10; i++, el = el.previousElementSibling) grown.observe(el);
  }

  function mark(): Mark | null {
    const el = lines?.lastElementChild;
    return el ? { el, top: el.getBoundingClientRect().top } : null;
  }

  /** V103-12 Already at the bottom: the lines move from where `at` showed, on the
   * compositor (a transform), so scrolling and stick-to-bottom never wait on it. V116-34 On a
   * spring (slide.ts): lines that come mid-slide add to it without losing its speed. More than
   * half the chat at once just shows. */
  function glide(at: Mark) {
    if (!lines || !list || !at.el.isConnected || reduced()) return stopGlide();
    // Both tops are drawn with the playing slide's offset, so this is how far the lines moved.
    const moved = at.top - at.el.getBoundingClientRect().top;
    if (!(Math.abs(moved) >= 1)) return;
    const now = performance.now();
    const was = spring ? slideAt(spring, now) : { x: 0, v: 0 };
    stopGlide();
    const distance = was.x + moved;
    if (distance > list.clientHeight / 2) return;
    note('glide', distance);
    spring = slideFrom(distance, was.v, now);
    const k = keyframes(spring);
    slide = lines.animate(
      k.offsets.map((y) => ({ transform: `translateY(${y}px)` })),
      { duration: k.ms, easing: 'linear' },
    );
    const mine = slide;
    mine.onfinish = () => {
      if (slide !== mine) return;
      slide = null;
      spring = null;
    };
  }

  /** The user scrolls or jumps: the lines go where they really are. */
  function stopGlide() {
    slide?.cancel();
    slide = null;
    spring = null;
  }

  // V108-C05 The list's own height changed: the message box grew with a long message or a
  // reply bar, or shrank again. At the bottom it stays there; scrolled up, the lines over the
  // box stay over it instead of going under it.
  let boxHeight = 0;
  const box = new ResizeObserver(() => {
    if (!list || away()) return;
    const was = boxHeight;
    boxHeight = list.clientHeight;
    tall = boxHeight;
    if (!was || was === boxHeight) return;
    note('height', boxHeight, was);
    const top = scroll.resized(metrics(list), was);
    if (Math.abs(top - list.scrollTop) >= 1) {
      stopScroll(list);
      list.scrollTop = top;
    }
    measure();
  });
  onDestroy(() => box.disconnect());
  $effect(() => {
    const el = list;
    if (!el) return;
    boxHeight = 0;
    box.observe(el);
    return () => box.unobserve(el);
  });

  // C5 Pause key, V108-C04: only the modifier alone; in text fields only Alt (pauseKey.ts). Typing
  // lets a hover pause go until the mouse moves again.
  $effect(() => {
    const key = c.pauseKey;
    const sync = (e: KeyboardEvent) => {
      if (asleep()) return;
      const inField = editable(e.target);
      if (inField && e.type === 'keydown' && !MODIFIERS.has(e.key)) scroll.typed();
      scroll.key(pauseHeld(key, e, inField));
    };
    const release = () => scroll.key(false);
    addEventListener('keydown', sync);
    addEventListener('keyup', sync);
    addEventListener('blur', release);
    return () => {
      removeEventListener('keydown', sync);
      removeEventListener('keyup', sync);
      removeEventListener('blur', release);
    };
  });

  // C5 Last-read line: placed when the window loses focus or the tab is left.
  $effect(() => {
    if (!c.lastReadLine) {
      lastRead = null;
      return;
    }
    const mark = () => {
      if (!asleep()) lastRead = room.messages.at(-1)?.id ?? null;
    };
    addEventListener('blur', mark);
    return () => {
      removeEventListener('blur', mark);
      const last = room.messages.at(-1)?.id;
      if (readKey && last) readMarks.set(readKey, last);
    };
  });

  // V114-M52 Its tab goes out of sight: as if the tab was left. A hover or key pause ends, and the
  // last-read line goes where a chat opened again would have it.
  $effect(() => {
    if (!asleep()) return;
    untrack(() => {
      scroll.exit();
      scroll.key(false);
      const last = room.messages.at(-1)?.id ?? null;
      if (c.lastReadLine) lastRead = last;
      if (readKey && last) readMarks.set(readKey, last);
    });
  });

  /** F6 Near-duplicates go when the setting says hide. */
  const hideSimilar = $derived(settings.v.highlights.similar.hide);
  /** U4 Streamer mode keeps mod actions, deleted lines and whispers off the stream. */
  const hideMod = $derived(streamer.hides('hideModActions'));
  const hideWhispers = $derived(streamer.hides('hideWhispers'));
  const shown = $derived(
    hideSimilar || hideMod || hideWhispers || room.onlyHere
      ? room.messages.filter(
          (m) =>
            // V108-N12 Shared Chat: "only this channel" hides other channels' lines.
            !(room.onlyHere && m.source) &&
            !(hideSimilar && m.flags.includes('similar')) &&
            !(hideMod && (m.notice?.kind === 'moderation' || m.flags.includes('deleted'))) &&
            !(hideWhispers && m.flags.includes('whisper')),
        )
      : room.messages,
  );

  /** V107-M6 Only the newest lines are drawn; scrolled up or paused, what's drawn stays put
   * (chatScroll.svelte.ts). */
  const newest = $derived(scroll.drawn);
  /** V118-24 Linux: what was drawn when the tab went out of sight; its new lines are drawn when it shows. */
  let left = $state.raw<readonly ChatMessage[] | null>(null);
  $effect.pre(() => {
    const out = linux && asleep();
    untrack(() => (left = out ? (left ?? newest) : null));
  });
  const drawn = $derived(left ?? newest);
  $effect(() => note('away', away() ? 1 : 0));

  // V108-C01 A chat that opens (a tab switch) draws its newest FIRST lines; the rest of the window
  // goes in the frame after they're on screen, so an emote-spam chat isn't one 50+ ms task.
  // Lines put in above move nothing: at the bottom it stays there, else on the same line.
  let widening = 0;
  $effect(() => {
    if (!scroll.narrow || !drawn.length || widening || away()) return;
    widening = requestAnimationFrame(() => {
      widening = requestAnimationFrame(() => {
        const anchor = lines?.lastElementChild;
        const top = anchor?.getBoundingClientRect().top ?? 0;
        widening = 0;
        note('window', drawn.length);
        if (!scroll.widen()) return;
        void tick().then(() => {
          if (sticks) return toBottom();
          const moved = anchor?.isConnected ? anchor.getBoundingClientRect().top - top : 0;
          if (list && Math.abs(moved) >= 1) list.scrollTop += moved;
          measure();
        });
      });
    });
  });
  onDestroy(() => cancelAnimationFrame(widening));

  /** Near the top, older lines were put in above (chatScroll): the view stays on the same lines.
   * Measured before the lines are drawn. */
  function anchorOlder() {
    note('older', drawn.length);
    const anchor = lines?.firstElementChild;
    const top = anchor?.getBoundingClientRect().top ?? 0;
    void tick().then(() => {
      scroll.grew();
      // Scroll anchoring usually keeps it already; this covers what it doesn't.
      const moved = anchor?.isConnected ? anchor.getBoundingClientRect().top - top : 0;
      if (list && Math.abs(moved) >= 1) list.scrollTop += moved;
    });
  }

  /** V114 At the bottom of a capped window, newer lines went in below and the oldest drawn ones
   * left the top: the view stays on the same lines. */
  function anchorNewer() {
    const anchor = lines?.lastElementChild;
    const top = anchor?.getBoundingClientRect().top ?? 0;
    void tick().then(() => {
      scroll.grew();
      const moved = anchor?.isConnected ? anchor.getBoundingClientRect().top - top : 0;
      if (list && Math.abs(moved) >= 1) list.scrollTop += moved;
      measure();
    });
  }

  $effect(() => userMenus.track());

  /** C25 Messages that start a new day, by id. V114 Over the drawn lines only, from the day of the
   *  line above them: the same rows as over the whole chat, without a pass over every line per batch. */
  const dayStarts = $derived.by(() => {
    const first = drawn[0];
    const at = first ? shown.indexOf(first) : -1;
    return findDayStarts(drawn, at > 0 ? shown[at - 1].ts : Date.now());
  });

  /** V101-01 Stripe per line, kept while it's drawn (V114: not over every line of the chat). */
  let striped = new Map<string, boolean>();
  const stripe = $derived.by(() => {
    if (!c.alternateLines) return null;
    striped = stripes(drawn.map((m) => m.id), striped);
    return striped;
  });

  function toBottom() {
    letGo();
    // V116-34 A wheel glide headed for the bottom keeps to it by itself: one owner of scrollTop.
    if (list && glidingToEnd(list)) return measure();
    if (list) {
      stopScroll(list);
      list.scrollTop = list.scrollHeight;
    }
    measure();
  }

  const metrics = (l: HTMLElement) => ({ top: l.scrollTop, height: l.scrollHeight, client: l.clientHeight });

  function measure() {
    if (list) scroll.measured(metrics(list));
  }

  /** V101-31 An empty or short chat has nothing to scroll to. */
  const scrolls = () => !!list && list.scrollHeight > list.clientHeight;

  // Only the user leaves the bottom: wheel, keys or the scrollbar. Lines loading above,
  // images sizing in and old lines dropping off also move the position; while
  // following, those just snap back down. Following starts again on the way down, or
  // when nothing is left to scroll: a smooth scroll up (V103-11) spends its first frames
  // near the bottom (chatScroll.svelte.ts).
  function onscroll() {
    if (!list) return;
    tips.drop();
    const next = scroll.scrolled(metrics(list));
    if (next === 'bottom') toBottom();
    else if (next === 'older') anchorOlder();
    else if (next === 'newer') anchorNewer();
  }

  function leave() {
    scroll.leave();
    stopGlide();
  }

  function onwheel(e: WheelEvent) {
    letGo();
    if (e.deltaY < 0 && scrolls()) leave();
  }

  function onkeydown(e: KeyboardEvent) {
    if (picked !== null && !composing(e) && lineKeyDown(e)) return;
    enterClicks(e);
    if (['PageUp', 'PageDown', 'ArrowUp', 'ArrowDown', 'Home', 'End'].includes(e.key)) letGo();
    // Alt+Up is the line selection, which holds still without leaving the bottom (F54).
    if (['PageUp', 'ArrowUp', 'Home'].includes(e.key) && !e.altKey && scrolls()) leave();
  }

  /** V108-F57d This list's name for its keyboard pick; its lines read it from the context. */
  const owner = Symbol('list');
  setContext(HOVER_OWNER, owner);
  /** V108-F54 The line picked with Alt+Up / Alt+Down (hotkeys chat.lineUp, chat.lineDown). */
  let picked = $state<string | null>(null);
  /** V110-A11 Reader mode: newest lines, read out at most every READER_MS through a polite live region. Off: no timer, no tracking. */
  let announced = $state('');
  /** undefined: reader mode is off. */
  let readLast: string | null | undefined;
  let readTimer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    if (!c.screenReader) {
      readLast = undefined;
      clearTimeout(readTimer);
      readTimer = undefined;
      announced = '';
      return;
    }
    const list = room.messages;
    readLast ??= list.at(-1)?.id ?? null;
    readTimer ??= setTimeout(() => {
      readTimer = undefined;
      const r = readout(room.messages, readLast ?? null);
      readLast = r.last;
      if (r.text) announced = r.text;
    }, READER_MS);
  });
  onDestroy(() => clearTimeout(readTimer));
  /** What a screen reader hears for the picked line. */
  const heard = $derived(picked !== null ? (room.find(picked) ? lineLabel(room.find(picked)!) : '') : '');

  function setPicked(id: string | null) {
    picked = id;
    pickHot(owner, id);
    if (linux) inPlace(() => scroll.pick(id !== null));
    else scroll.pick(id !== null);
  }

  /** V118-24 Lines that `draw` puts in above move nothing (WebKitGTK has no scroll anchoring). */
  function inPlace(draw: () => void) {
    const n = drawn.length;
    const anchor = lines?.lastElementChild;
    const top = anchor?.getBoundingClientRect().top ?? 0;
    draw();
    if (drawn.length <= n) return;
    void tick().then(() => {
      const moved = anchor?.isConnected ? anchor.getBoundingClientRect().top - top : 0;
      if (list && Math.abs(moved) >= 1) list.scrollTop += moved;
      measure();
    });
  }

  // V118-24 Selected text keeps as many lines drawn as elsewhere, so it stays while new lines come.
  $effect(() => {
    if (!linux) return;
    const check = () => {
      const s = getSelection();
      const on = !!s && !s.isCollapsed && !!list?.contains(s.anchorNode);
      inPlace(() => scroll.select(on));
    };
    document.addEventListener('selectionchange', check);
    return () => document.removeEventListener('selectionchange', check);
  });

  /** The line el, when it takes part: a deleted line the setting hides isn't drawn. */
  const lineEl = (id: string) => list?.querySelector<HTMLElement>(`.line[data-id="${CSS.escape(id)}"]`) ?? null;

  /** Moves the pick one line (-1 older, 1 newer); past the newest line it ends. False = not handled. */
  export function pickLine(dir: -1 | 1, repeat = false): boolean {
    if (!list) return false;
    const ids = drawn
      .filter((m) => !(m.flags.includes('deleted') && c.deleted === 'hidden'))
      .map((m) => m.id);
    const next = stepLine(ids, picked, dir);
    if (next === null) {
      if (picked === null) return false;
      clearPick(true);
      return true;
    }
    setPicked(next);
    list.focus({ preventScroll: true });
    void tick().then(() => {
      const el = picked === next ? lineEl(next) : null;
      if (!el || !list) return;
      const delta = revealDelta(el.getBoundingClientRect(), list.getBoundingClientRect(), 12);
      // Reduce motion: no smooth scroll; held keys jump too.
      if (delta) list.scrollBy({ top: delta, behavior: repeat || reduced() ? 'auto' : 'smooth' });
    });
    return true;
  }

  /** Ends the pick; `back` hands the keyboard back to the message box. */
  function clearPick(back = false) {
    if (picked === null) return;
    setPicked(null);
    if (back) onleave?.();
  }

  /** Enter or R, P, M on the picked line press the buttons it shows, or open its menu. */
  function lineKeyDown(e: KeyboardEvent): boolean {
    const key = lineKey(e);
    const el = picked !== null ? lineEl(picked) : null;
    if (!key || !el) return false;
    e.preventDefault();
    if (key === 'clear') clearPick(true);
    else if (key === 'menu') {
      const r = el.getBoundingClientRect();
      el.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: r.left + 24, clientY: r.top + r.height / 2 }));
    } else {
      // Only what the line offers: the same buttons the pointer gets.
      const btn = el.querySelector<HTMLElement>(key === 'reply' ? '[data-reply]' : '[data-pin]');
      btn?.click();
      if (key === 'reply' && btn) clearPick();
    }
    return true;
  }

  function onfocusout(e: FocusEvent) {
    // A menu or pop-up from the line takes the focus for a while; the pick stays for it.
    if (picked === null || menu.open || (e.relatedTarget instanceof Node && list?.contains(e.relatedTarget))) return;
    clearPick();
  }

  // The picked line left the chat (cleared, or scrolled out of the history).
  $effect(() => {
    if (picked !== null && !room.find(picked)) untrack(() => clearPick());
  });
  onDestroy(() => pickHot(owner, null));

  function onpointerdown(e: PointerEvent) {
    // V113-03 A press ends a jump's slide.
    letGo();
    // The pointer takes over from the keyboard.
    if (picked !== null && !(e.target as HTMLElement).closest('.acts, .end-reply')) clearPick();
    const tick = e.button === 0 ? marks?.pick(e.clientX, e.clientY) : null;
    if (tick) tickPress(tick, e);
    if (!list || e.clientX < list.getBoundingClientRect().right - 14) return;
    scroll.drag(true);
    stopGlide();
    letGo();
    // V110-F81 A cancelled pointer lets go too, or the chat would stop following for good.
    const release = () => {
      removeEventListener('pointerup', release);
      removeEventListener('pointercancel', release);
      scroll.drag(false);
    };
    addEventListener('pointerup', release);
    addEventListener('pointercancel', release);
  }

  /** V110-C55 A press on a scrollbar tick goes to its line when let go in place. A drag of the
   *  thumb or a held press on the track is the scrollbar's own. */
  let endPress: (() => void) | null = null;
  function tickPress(id: string, e: PointerEvent) {
    // V110-F21 One press at a time, and its listeners go with the press (a cancel, a close).
    endPress?.();
    const { clientX: x, clientY: y } = e;
    const stop = () => {
      removeEventListener('pointerup', done);
      removeEventListener('mouseup', done);
      removeEventListener('pointercancel', stop);
      endPress = null;
    };
    const done = (up: MouseEvent) => {
      stop();
      if (Math.hypot(up.clientX - x, up.clientY - y) < 4) jump(id);
    };
    addEventListener('pointerup', done);
    addEventListener('mouseup', done);
    addEventListener('pointercancel', stop);
    endPress = stop;
  }
  onDestroy(() => endPress?.());

  /** V113-02 Starting a reply brings the chat back to live, as the pill does. */
  function reply(id: string) {
    jumpDown();
    onreply(id);
  }

  function jumpDown() {
    scroll.toNewest();
    stopGlide();
    toBottom();
  }

  /** 1.41 The emote card on screen. */
  let card = $state<CardTarget | null>(null);

  /** What the lines' emotes, names and links act on (lineEvents.ts). */
  function host(): LineHost {
    return {
      channel: room.login,
      account: room.account,
      senderOf: (el) => {
        const line = el.closest<HTMLElement>('[data-id]');
        return line ? room.find(line.dataset.id!)?.sender?.id : undefined;
      },
      openCard: (t) => (card = t),
      openMenu,
      onlink,
    };
  }

  // V106-31/32 Read the account's 7TV editor rights early, so the first right-click has them.
  let warmed: string | null = null;
  $effect(() => {
    const account = room.account;
    if (account && account !== warmed) {
      warmed = account;
      emotesIpc.editWarm(account).catch(() => {});
    }
  });

  /** Runs a typed command for the menus, e.g. `/hideuser x`. */
  function command(text: string): Promise<boolean> {
    return chatIpc
      .send(room.view, text)
      .then((a) => {
        if (a) onaction?.(a);
        return true;
      })
      .catch((err) => {
        toast.error(errorText(err));
        return false;
      });
  }

  function context(m: ChatMessage | undefined, login: string) {
    return {
      login,
      userId: m?.sender?.login === login ? m.sender.id : null,
      display: m?.sender?.login === login ? m.sender.display : null,
      msgId: m?.id ?? null,
      msg: m ? plainText(m.body) : null,
      msgTime: m?.ts ?? null,
    };
  }

  /** M12 Their badges: the line the name was on, else their latest line here. */
  function badgesOf(login: string, m: ChatMessage | undefined) {
    if (m?.sender?.login === login) return m.sender.badges;
    for (let i = room.messages.length - 1; i >= 0; i--) {
      const s = room.messages[i].sender;
      if (s?.login === login) return s.badges;
    }
    return undefined;
  }

  /** Right-click a name: the same menu as in the viewer list (nameMenu.ts). */
  function userMenu(e: MouseEvent, login: string, m: ChatMessage | undefined) {
    openMenu(
      e,
      nameMenu({
        channel: room.login,
        account: room.account,
        view: room.view,
        login,
        msg: m,
        standing: standingOf(badgesOf(login, m)),
        run: command,
        onaction,
        onmention,
        onprefill,
      }),
    );
  }

  /** Right-click a message: reply, copy, translate (C17), your own entries (S1), plugins' (S5).
   * V110-U66 What shows and where comes from the message menu's layout (Settings › Menus). */
  function messageMenu(e: MouseEvent, m: ChatMessage) {
    const login = m.sender?.login ?? '';
    // V111-59 Chatterino's {input.text} and {element.copytext}, for your entries.
    const ctx = { ...context(m, login), input: inputText?.() || null, copy: copyTextAt(e) };
    const own = userMenus.current.message;
    // V107-R14 Rust's answer for this line (may.rs): user actions on everyone but the
    // broadcaster, who can still be pinned (V101-34) and deleted when Twitch allows it.
    const w = caps && m.sender && !m.notice ? whose(m.sender, room.account, room.login) : null;
    const at = (act: ModAct) => w !== null && may(caps, act, w, m.ts).offered;
    const canMod = at('user');
    const canPin = !canMod && at('pin');
    const canDelete = canPin && at('delete');
    const standing = standings.of(room.login, login, standingOf(m.sender?.badges));
    const line = !!m.sender && !m.notice;
    const logs = line ? jumpInLogs(room.login, m)[0] : undefined;
    const logsUrl = line ? logsMessageUrl(room.login, m) : null;
    const menu: MessageCtx = {
      login,
      msgId: m.id,
      line,
      deleted: m.flags.includes('deleted'),
      reply: canReply,
      translated: !!m.translation,
      search: !!onaction,
      mention: !!onmention,
      logsLink: !!logs,
      mod:
        canMod && caps
          ? {
              login,
              roles: caps.roles,
              onMod: onModTarget(caps, standing?.mod),
              standing,
              presets: timeouts(),
              run: command,
              warn: () => onprefill?.(`/warn ${login} `),
            }
          : null,
      pinLine: canPin,
      del: canMod || canDelete,
      // V114-14 Any account that moderates here; Twitch's answer says when it lacks the scope.
      blockPhrase: canMod || canDelete ? () => openPhrase(plainText(m.body), e) : null,
      run: command,
      act: {
        reply: () => reply(m.id),
        translate: () => chatxIpc.translate(room.view, m.id).catch((err) => toast.error(errorText(err))),
        search: () => onaction?.({ type: 'search', query: `from:${login}` }),
        logs: () => openInLogs(room.login, login, m.source?.roomId),
        showInLogs: () => logs?.run(),
        copyMessage: () => void copy(plainText(m.body), 'Message'),
        copyFull: () =>
          void copy(fullMessage(m, settings.v.chat.names, settings.v.chat.timestamps, m.sender ? settings.v.chat.users[m.sender.id] : undefined), 'Message'),
        copyId: () => void copy(m.id, 'Message ID'),
        copyLogsLink: () => logsUrl && void copy(logsUrl, 'Link'),
        mention: () => onmention?.(login),
        copyName: () => void copy(login, 'Name'),
        hideUser: () => void hideUser(command, login),
      },
      entries: own.length ? toItems(own, (cmd) => runEntry(room.view, cmd, ctx, onaction)) : [],
      // S5, S9 Entries plugins added, for this kind of line.
      plugins: pluginItems(plugins.menus, 'message', lineKind(m), (p) =>
        pluginsIpc.runMenu(room.view, p.plugin, p.index, m.id).catch((err) => toast.error(errorText(err))),
      ),
    };
    openMenu(
      e,
      menuEntries(MESSAGE_DEF, menu, {
        view: room.view,
        context: ctx,
        onaction,
        prefill: onprefill,
        values: {
          nick: login,
          'display-nick': m.sender?.display ?? login,
          'user-id': m.sender?.id ?? '',
          'msg-id': m.id,
          msg: plainText(m.body),
          chan: room.login,
        },
      }),
    );
  }

  /** E4 Right-click an emote: card, copy, hide. Names and messages get their own menus. */
  function oncontextmenu(e: MouseEvent) {
    const target = e.target as HTMLElement;
    const el = target.closest<HTMLElement>('[data-emote]');
    if (el) return void emoteMenu(e, el, host());
    notEmote();
    if (target.closest('a, input, textarea')) return;
    const line = target.closest<HTMLElement>('[data-id]');
    const m = line ? room.find(line.dataset.id!) : undefined;
    // V110-C01 Shift+right-click replies at once, like the line's Reply button.
    if (m && canReply && shiftReply(e.shiftKey, m, canSend ? canSend() : true)) {
      e.preventDefault();
      hideTip();
      reply(m.id);
      return;
    }
    const name = target.closest<HTMLElement>('[data-user]');
    if (name) {
      e.preventDefault();
      hideTip();
      userMenu(e, name.dataset.user!, m);
    } else if (m && window.getSelection()?.isCollapsed !== false) {
      e.preventDefault();
      hideTip();
      messageMenu(e, m);
    }
  }

  /** V110-M20 A click on a name runs what Settings → Chat binds to it. False: the usercard opens. */
  function nameClick(e: MouseEvent, el: HTMLElement): boolean {
    const trigger = triggerOf(e);
    if (!trigger) return false;
    const login = el.dataset.user!;
    const line = el.closest<HTMLElement>('[data-id]');
    const m = line ? room.find(line.dataset.id!) : undefined;
    const mine = m?.sender?.login === login;
    const badges = badgesOf(login, m);
    const act = actionFor(c.nameClicks[trigger], {
      reply: canReply && mine && shiftReply(true, m!, canSend ? canSend() : true),
      mention: !!onmention,
      mod:
        !!caps &&
        may(caps, 'user', whose({ id: mine ? m!.sender!.id : '', login, badges }, room.account, room.login)).offered &&
        onModTarget(caps, standingOf(badges)?.mod).offered,
    });
    if (act === 'usercard') return false;
    e.preventDefault();
    hideTip();
    if (act === 'reply') reply(m!.id);
    else if (act === 'mention') onmention?.(login);
    else if (act === 'copy') void copy(login, 'Name');
    else if (act === 'timeout') void command(`/timeout ${login} ${defaultTimeout(c.timeoutPresets)}`);
    else if (act === 'ban') {
      openMenu(e, [{ label: `Ban ${login}`, icon: 'gavel', danger: true, confirm: 'Click to ban', run: () => void command(`/ban ${login}`) }]);
    } else if (act === 'logs') openInLogs(room.login, login, m?.source?.roomId);
    return true;
  }

  /** V110-M20 The middle button: its binding, or nothing (it used to start the page's auto-scroll). */
  function onauxclick(e: MouseEvent) {
    if (e.button !== 1) return;
    const el = (e.target as HTMLElement).closest<HTMLElement>('[data-user]');
    if (el && !nameClick(e, el)) openPart(e, el, host());
  }

  function onmousedown(e: MouseEvent) {
    if (e.button === 1 && (e.target as HTMLElement).closest('[data-user]')) e.preventDefault();
  }

  function onclick(e: MouseEvent) {
    const el = (e.target as HTMLElement).closest<HTMLElement>(
      `${PARTS},[data-reply],[data-thread],[data-jump],[data-whisper],[data-mod],[data-pin],[data-act],[data-retry],[data-unsent-copy]`,
    );
    if (!el) return;
    const d = el.dataset;
    if (d.retry !== undefined || d.unsentCopy !== undefined) {
      unsentClick(el, d.retry !== undefined);
    } else if (d.mod) {
      modClick(el, d.mod);
    } else if (d.act) {
      const act = readData<Act>(d.act);
      if (act) actClick(act);
    } else if (d.pin) {
      hideTip();
      menuHere = true;
      showMenu(el, pinItems(d.pin, command), 'end');
    } else if (d.user && nameClick(e, el)) {
      return;
    } else if (openPart(e, el, host())) {
      return;
    } else if (d.whisper) {
      whispers.show(d.whisper);
    } else if (d.reply) {
      reply(d.reply);
    } else if (d.thread && !e.shiftKey && !thread) {
      // V109-C01 The reply row opens the thread; Shift+click jumps to the parent.
      windowsIpc.openPanel(threadRoute(room.login, d.thread), `Thread · #${room.login}`, 380, 520).catch((err) => toast.error(errorText(err)));
    } else if (d.jump) {
      jump(d.jump, true);
    }
  }

  /** V111-53 "Show in chat" from a feed tab: the same jump as a reply's. */
  export function jumpTo(id: string) {
    jump(id);
  }

  /** `waited`: V114-M42 the chat's older lines were waited for already. */
  function jump(id: string, smooth = false, waited = false) {
    if (room.closed) return;
    stopGlide();
    if (list) stopScroll(list);
    const target = list?.querySelector<HTMLElement>(`[data-id="${CSS.escape(id)}"]`);
    if (!target) {
      // V114 Still queued as history (a chat that just opened): it all goes in now.
      room.reveal(id);
      // V107-M6 Not drawn yet: draw down from a little above it, then go there.
      if (scroll.drawAround(id)) void tick().then(() => jump(id, smooth, waited));
      // V114-M42 A chat that just opened: its older lines are still on their way, look again once they're in.
      else if (!waited && room.older.pending) void room.older.wait().then(() => jump(id, smooth, true));
      // V110-F93 The parent is no longer in the chat: say so instead of doing nothing.
      else if (!room.messages.some((x) => x.id === id)) toast.info('That message left the chat.');
      return;
    }
    scroll.jumped();
    const lit = () => {
      holdCentred(target);
      // Reduce motion: lit, then off, without the fade.
      target.animate([{ background: 'var(--accent-wash)' }, { background: 'transparent' }], {
        duration: 1200,
        easing: reduced() ? 'steps(1, end)' : 'ease-out',
      });
    };
    const ms = smooth && list ? slideMs(centreShift(viewBox(list), target.getBoundingClientRect()), reduced()) : 0;
    if (!ms) {
      scrollWithin(target, 'center');
      lit();
    } else slideTo(target, ms, lit);
  }

  const viewBox = (l: HTMLElement) => {
    const v = l.getBoundingClientRect();
    return { top: v.top + l.clientTop, height: l.clientHeight };
  };

  /** V113-03 Scrolls the list so `el` sits in the middle, easing out over `ms`. Aims at the line
   *  each frame, so lines sizing in meanwhile don't throw it. The wheel, keys, a press or the
   *  pill end it where it is (letGo). */
  let sliding = 0;
  function slideTo(el: HTMLElement, ms: number, done: () => void) {
    letGo();
    const start = performance.now();
    let prev = 0;
    const step = () => {
      if (!list || !el.isConnected) return void (sliding = 0);
      const p = Math.min(1, (performance.now() - start) / ms);
      const by = centreShift(viewBox(list), el.getBoundingClientRect());
      list.scrollTop += by * stepShare(prev, p);
      prev = p;
      if (p < 1) return void (sliding = requestAnimationFrame(step));
      sliding = 0;
      done();
    };
    sliding = requestAnimationFrame(step);
  }

  /** V110-F43 The line a jump went to stays in the middle while the layout settles (jumpHold.ts):
   *  lines sizing in, the pill's strip and history dropping off the top no longer move it away.
   *  The wheel, scroll keys, the scrollbar or the pill let go at once. */
  let held = 0;
  function holdCentred(el: HTMLElement) {
    letGo();
    const start = performance.now();
    let moved = start;
    const step = () => {
      const now = performance.now();
      if (!list || !el.isConnected || !holding(now, start, moved)) return void (held = 0);
      const view = list.getBoundingClientRect();
      const by = centreShift({ top: view.top + list.clientTop, height: list.clientHeight }, el.getBoundingClientRect());
      if (Math.abs(by) >= 1) {
        const top = list.scrollTop;
        list.scrollTop = top + by;
        if (Math.abs(list.scrollTop - top) >= 1) moved = now;
      }
      held = requestAnimationFrame(step);
    };
    held = requestAnimationFrame(step);
  }
  function letGo() {
    cancelAnimationFrame(held);
    held = 0;
    cancelAnimationFrame(sliding);
    sliding = 0;
  }
  onDestroy(letGo);

  /** V111-30 Retry or Copy on a "Not sent" line. */
  function unsentClick(el: HTMLElement, retry: boolean) {
    const id = el.closest<HTMLElement>('[data-id]')?.dataset.id;
    const u = id ? room.find(id)?.notice?.unsent : undefined;
    if (!u) return;
    if (!retry) return void copy(u.text, 'Text');
    // The line goes once taken, and comes back if the send can't be queued; no second click.
    if (el instanceof HTMLButtonElement) el.disabled = true;
    chatIpc.retry(room.view, id!).catch((err) => toast.error(errorText(err)));
  }

  /** S7 A plugin's piece was clicked. Links go through the link path instead. */
  function actClick(a: Act) {
    if (a.kind === 'user') chatIpc.openUsercard(room.login, a.login).catch((err) => toast.error(errorText(err)));
    else if (a.kind === 'run') command(a.text);
    else if (a.kind === 'jump') jump(a.id);
    else if (a.kind === 'copy') void copy(a.text, 'Text');
    else if (a.kind === 'insert') oninsert?.(a.text);
  }

  /** V114-14 The one open "Block a phrase" box. */
  let phrase = $state<{ text: string; anchor: { left: number; top: number; bottom: number } } | null>(null);

  function openPhrase(text: string, e: MouseEvent) {
    phrase = { text, anchor: { left: e.clientX, top: e.clientY, bottom: e.clientY } };
  }

  async function sendPhrase(term: string) {
    if (!room.account) {
      toast.error('Sign in to block phrases.');
      return false;
    }
    try {
      await modIpc.addBlockedTerm(room.account, room.login, term);
      toast.success('Phrase blocked.');
      return true;
    } catch (err) {
      toast.error(errorText(err));
      return false;
    }
  }

  /** M10 The one open reason box: Warn on a line asks for the reason there. */
  let warning = $state<{ login: string; anchor: { left: number; top: number; bottom: number; right: number } } | null>(null);

  async function sendWarn(text: string) {
    const who = warning?.login ?? '';
    const ok = await command(text);
    if (ok) toast.success(`Warned ${who}.`);
    return ok;
  }

  /** V101-33 Mod mode's buttons (M10): delete the line, time out, warn, ban or unban its sender. */
  function modClick(el: HTMLElement, action: string) {
    const id = el.closest<HTMLElement>('[data-id]')?.dataset.id;
    const login = el.closest<HTMLElement>('[data-login]')?.dataset.login;
    const secs = Number(el.dataset.secs);
    if (!id || !login) return;
    if (action === 'delete') command(`/delete ${id}`);
    else if (action === 'timeout' && secs > 0) command(`/timeout ${login} ${secs}`);
    else if (action === 'warn') {
      const r = el.getBoundingClientRect();
      // The button's tip would sit on the box's field.
      hideTip();
      warning = { login, anchor: { left: r.left, top: r.top, bottom: r.bottom, right: r.right } };
    }
    else if (action === 'ban') command(`/ban ${login}`);
    // V107-R22b Twitch says when they aren't banned.
    else if (action === 'unban') command(`/unban ${login}`);
  }

  // c-4 Tips for badges, links and emoji; one that loses its line goes with it.
  const tips = lineTips(() => lines);
  onDestroy(tips.drop);
</script>

<div class="wrap">
  <!-- Clicks and hovers are delegated from the lines' links, names and buttons, which
       are the interactive parts. -->
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions, a11y_mouse_events_have_key_events, a11y_no_noninteractive_tabindex -->
  <div
    class="list"
    data-glide="carry"
    style:overflow-anchor={sticks && c.smoothNewMessages ? 'none' : null}
    class:sep={c.separators}
    class:reserve={scroll.pill}
    bind:this={list}
    {onscroll}
    {onwheel}
    {onkeydown}
    {onpointerdown}
    {onfocusout}
    {onclick}
    {onauxclick}
    {onmousedown}
    {oncontextmenu}
    onmouseover={tips.onmouseover}
    onmouseout={tips.onmouseout}
    onmousemove={(e) => scroll.move(e.clientX, e.clientY)}
    onmouseenter={(e) => scroll.enter(e.clientX, e.clientY)}
    onmouseleave={() => scroll.exit()}
    role="log"
    tabindex={c.screenReader ? 0 : -1}
    aria-label={c.screenReader ? 'Chat' : undefined}
    data-arrows
    aria-live="off"
  >
    <!-- V116-34 The slide moves the lines with a transform; clipped here, so a slide never
         lengthens the list (it did: the end moved under stick-to-bottom every frame). -->
    <div class="slide-clip"><div bind:this={lines}>
      {#each drawn as m (m.id)}
        {#if dayStarts.has(m.id)}<DateRow label={formatDate(new Date(m.ts))} />{/if}
        <!-- V110-A-idea One line that throws shows a plain row; the rest of the chat keeps going. The boundary adds no element. -->
        <svelte:boundary>
          <Line {m} channel={room.login} {canReply} stripe={stripe?.get(m.id) ?? false} mod={lineMod} replyHidden={hideFor} />
          {#snippet failed()}<div class="line broke" data-id={m.id}>Couldn’t show this line</div>{/snippet}
        </svelte:boundary>
        {#if m.id === lastRead && m.id !== shown.at(-1)?.id}<hr class="last-read" />{/if}
      {/each}
    </div></div>
  </div>
  {#if c.scrollMarks}<ScrollMarks bind:this={marks} {list} {lines} messages={drawn} />{/if}
  <!-- V108-F54 The picked line, read out once as it is picked. -->
  <div class="sr-only" aria-live="polite">{heard}</div>
  {#if c.screenReader}<div class="sr-only" aria-live="polite" aria-atomic="true">{announced}</div>{/if}
  {#if phrase}
    {#key phrase}<BlockPhraseBox text={phrase.text} anchor={phrase.anchor} send={sendPhrase} onclose={() => (phrase = null)} />{/key}
  {/if}
  {#if warning}
    {#key warning}<WarnBox login={warning.login} anchor={warning.anchor} send={sendWarn} onclose={() => (warning = null)} />{/key}
  {/if}
  {#if card}
    {#key card}<EmoteCard target={card} login={room.login} account={room.account} onclose={() => (card = null)} />{/key}
  {/if}
  {#if scroll.pill}
    <button class="more" in:pillIn onclick={jumpDown} title={cut > 0 ? `${formatNumber(cut)} older lines dropped` : undefined}>
      <Icon name="arrowDown" size={13} />
      <span class="more-text">{fresh > 0 ? `${formatNumber(fresh)} new` : following ? 'Paused' : 'More messages'}{cut > 0 ? ` · ${formatNumber(cut)} dropped` : ''}</span>
    </button>
  {/if}
</div>

<style>
  .slide-clip {
    overflow: clip;
  }
  /* V102-17 min-width 0: as a flex item of the chat's body it would otherwise be as wide as
     the widest line that can't wrap (a reply's one-line "Replying to …" header), and every
     line in a narrow chat got that width and was cut off on the right. */
  .wrap {
    position: relative;
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
  }
  /* U8 Wallpaper behind chat only (design/theme.ts sets the values). */
  :global(:root[data-wall='chat']) .wrap {
    isolation: isolate;
    overflow: hidden;
  }
  :global(:root[data-wall='chat']) .wrap::before {
    content: '';
    position: absolute;
    inset: calc(var(--wall-blur) * -2);
    z-index: -1;
    pointer-events: none;
    background: var(--wall-image) center / var(--wall-size) var(--wall-repeat);
    opacity: var(--wall-opacity);
    filter: blur(var(--wall-blur));
  }
  .list {
    flex: 1;
    overflow-y: auto;
    overflow-x: hidden;
    /* V113-01 No padding under the last line: it sits as close to the box as the line spacing allows. */
    padding: 4px 0 0;
    /* V115-S2 Opaque like the chat (ChatView, ThreadView), so it scrolls on its own layer instead
       of repainting. See-through under a wallpaper: --page covers the window kind, this the chat kind. */
    background: var(--page);
  }
  :global(:root[data-wall='chat']) .list {
    background: transparent;
  }
  /* The picked line shows the focus (the hover look and its buttons), not the list. */
  .list:focus {
    outline: none;
  }
  .sep :global(.line) {
    border-bottom: 1px solid var(--border);
  }
  /* V114-46 The newest line keeps the 1px but not the colour: the box's own top border is the
     line under it. Two hairlines sat there, and where a row is not a whole pixel tall (15px
     text at 100 % scaling) a 1px strip of the page showed between them. */
  .sep :global(.line:last-child) {
    border-bottom-color: transparent;
  }
  .last-read {
    margin: 2px 10px;
    border: 0;
    border-top: 2px solid var(--red);
    opacity: 0.7;
  }
  /* V112-26 (user) While the pill shows, the lines run on under it and only the pill's strip
     (8px under + 26px pill + 6px above) fades them, to a quarter: they stay readable there and
     the solid pill stands out. The list keeps its height, so no line moves when the pill comes.
     A mask, not a colour, so it fades to whatever is behind (theme or wallpaper). */
  .reserve {
    /* The scrollbar's 11px (design/tokens.css) is a second, solid layer, so it isn't faded. */
    -webkit-mask-image: linear-gradient(to bottom, #000 calc(100% - 40px), rgb(0 0 0 / 0.25)), linear-gradient(#000, #000);
    mask-image: linear-gradient(to bottom, #000 calc(100% - 40px), rgb(0 0 0 / 0.25)), linear-gradient(#000, #000);
    -webkit-mask-size: calc(100% - 11px) 100%, 11px 100%;
    mask-size: calc(100% - 11px) 100%, 11px 100%;
    -webkit-mask-position: left top, right top;
    mask-position: left top, right top;
    -webkit-mask-repeat: no-repeat;
    mask-repeat: no-repeat;
  }
  /* V110-A-idea The row that stands in for a line that failed to draw. */
  .broke {
    padding: 2px 10px;
    color: var(--dim);
    font: var(--chat-size) / var(--lh) var(--chat-font);
  }
  .more {
    position: absolute;
    bottom: 8px;
    left: 50%;
    transform: translateX(-50%);
    display: flex;
    align-items: center;
    gap: 6px;
    height: 26px;
    /* N2-4 One line always; a long "dropped" part gets the ellipsis. */
    max-width: calc(100% - 16px);
    white-space: nowrap;
    overflow: hidden;
    padding: 0 12px;
    background: var(--elevated);
    border: 1px solid var(--border-strong);
    border-radius: var(--r-control);
    box-shadow: var(--shadow-pop);
    font-size: 0.8rem;
    font-weight: 600;
  }
  .more-text {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis; /* N2-4 */
  }
  .more:hover {
    background: var(--elevated-2);
  }
</style>
