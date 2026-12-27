<!-- Message box (1.8, C6, C21): `@`, `:` and `!` suggestions (emotes, emoji E1, bot
     commands C13), Tab completion, the emote menu (1.40), length counter, slow mode and
     timeout countdown, replies. Enter sends; Ctrl+Enter sends and keeps the text for
     sending again. Up recalls what you sent. Pasted or dropped images go to your upload host (V105-11).
     V108-N09 Suggestions as a row, V108-N20 quick replies, V108-N23 the watch streak prompt. -->
<script lang="ts">
  import { emojiShortcodes, expandShortcodes } from '../emotes/emoji';
  import { autosize } from '../../lib/autosize';
  import { tick, untrack } from 'svelte';

  import { composing } from '../../lib/keys';

  import Icon from '../../components/Icon.svelte';
  import IconButton from '../../components/IconButton.svelte';
  import { openMenuAt } from '../../components/menu.svelte';
  import { chatIpc } from '../../ipc/chat';
  import { modIpc } from '../../ipc/moderation';
  import type { ChatMessage } from '../../ipc/bindings/ChatMessage';
  import type { UiAction } from '../../ipc/bindings/UiAction';
  import { accounts } from '../../lib/accounts.svelte';
  import { missingSignIn, needsKind } from '../../lib/gate';
  import NeedsSignIn from '../../components/NeedsSignIn.svelte';
  import { settings } from '../../lib/settings.svelte';
  import { commaStart, commaStep, commaValue, insert, keepExact, startsMessage, wordAt, type CommaPlan, type Word } from './completion';
  import { formatNumber } from '../../lib/format';
  import { commandAt, commandHint, commandMatches, tabTakes } from './commandTab';
  import { argAt, argMatches } from './commandArgs';
  import { pluginsIpc } from '../../ipc/plugins';
  import { mods, PIN_LENGTHS } from '../modview/moderation.svelte';
  import { plugins } from '../plugins/plugins.svelte';
  import BitsButton from './BitsButton.svelte';
  import { CheerBox } from './bits.svelte';
  import { btnMemo, remember } from './btnCache';
  import { catalogs } from './catalog.svelte';
  import { shownName } from './names';
  import { cheerTotal, setCheer } from './cheer';
  import { ChatSend, leftOver, type CheerAsk, type Held } from './cheerSend';
  import { SendHold } from './sendHold';
  import CheerConfirm from './CheerConfirm.svelte';
  import { chatxIpc } from '../../ipc/chatx';
  import EmoteButton from './EmoteButton.svelte';
  import IdentityButton from './IdentityButton.svelte';
  import QuickReplies from './QuickReplies.svelte';
  import RewardsMenu from './RewardsMenu.svelte';
  import type { ChatRoom } from './room.svelte';
  import { MAX_CHARS, sendLength } from './sendLength';
  import { SideFold } from './sideFold.svelte';
  import { tooltip } from '../../components/tooltip.svelte';
  import { Sources } from './sources.svelte';
  import { suggestKey } from './suggestKeys';
  import SuggestList from './SuggestList.svelte';
  import UploadConfirm from './UploadConfirm.svelte';
  import { useUploads } from './upload.svelte';
  import { SHOWN, type EmoteName, type Item } from './suggestions';
  import { draftKey, dropLoneHigh, loadDraft, pasteCut, saveDraft, syncRecall, upRecalls } from './inputState';
  import { tabNames } from './people';
  import { TAB_LIMIT, wrap } from './tabStrip';
  import TabStrip from './TabStrip.svelte';
  import { pinText } from './pinSend';
  import { plainText } from './text';
  import { errorText, rawError } from '../../lib/errors';
  import type { TokenKind } from '../../ipc/bindings/TokenKind';
  import { standingIpc } from '../../ipc/standing';
  import ChatLock from './ChatLock.svelte';
  import { lockedWhy, refocusBox } from './chatLock';
  import { Standing } from './standing.svelte';
  import type { SendOverride } from './sendOverride';

  interface Props {
    room: ChatRoom;
    replyTo: ChatMessage | null;
    onsignin: () => void;
    /** What a command asked the window to do (S1). */
    onaction?: (a: UiAction) => void;
    /** V113-07 Something above the box (the resub share) takes the send for a while. */
    override?: SendOverride | null;
  }

  let { room, replyTo = $bindable(), onsignin, onaction, override = null }: Props = $props();

  /** The counter shows from here on. */
  const SHOW_COUNT = 400;
  const HISTORY = 20;

  let box = $state<HTMLTextAreaElement>();
  /** The message box with its buttons: suggestions line up with it (V102-03). */
  let row = $state<HTMLElement>();
  /** Narrow chat: the side buttons fold into one "…" menu. */
  const side = new SideFold(
    () => row,
    () => settings.v.chat.sendButton,
  );
  $effect(() => (canChat ? side.watch() : undefined));
  // V110-F86 The draft and the Up lines stay with the chat while its tab is away and, as text, across restarts.
  // svelte-ignore state_referenced_locally
  const key = draftKey(room.account, room.login);
  const kept = loadDraft(key);
  let text = $state(kept.text);
  let error = $state('');
  let sent: string[] = kept.sent;
  let recall = -1;
  const uid = $props.id();
  const listId = `${uid}-suggest`;
  $effect(() => {
    const t = text;
    untrack(() => saveDraft(key, t, sent));
  });
  let now = $state(Date.now());

  interface Suggest {
    word: Word;
    items: Item[];
    index: number;
    /** V1051-05 A `/combo`, `/paint` or `/badge` argument: Enter sends, Tab or a click fills. */
    arg?: boolean;
  }
  let suggest = $state<Suggest | null>(null);
  /** Tab cycling through matches for one word. V118-92 What shows meanwhile: `emotes`, the emotes
   *  among them, as the carousel; `list`, the same matches as rows. */
  interface Cycle {
    word: Word;
    items: string[];
    index: number;
    comma?: CommaPlan;
    emotes?: Map<string, EmoteName>;
    list?: Item[];
  }
  let cycle = $state<Cycle | null>(null);
  /** V118-92 Whether the list shows all its rows, not only the first ones. */
  let listOpen = $state(false);
  const listing = $derived(suggest ?? (cycle?.list ? { items: cycle.list, index: cycle.index, arg: false } : null));
  /** S5 Plugins are being asked for matches. */
  let asking = false;
  /** V105-11 Images pasted or dropped, and the first-upload question. */
  const up = useUploads({
    login: () => room.login,
    row: () => row,
    insert: (link) => void insertAtCaret(link),
    fail: (m) => flash(m),
  });
  /** V107-Bn A pasted cheer word asks first: a copied chat line never spends on Enter. */
  let pastedCheer = false;
  const isCheermote = (p: string) => !!catalogs.cheermote(room.login, p);
  function onpaste(e: ClipboardEvent) {
    const pasted = e.clipboardData?.getData('text') ?? '';
    if (cheerTotal(pasted, isCheermote) > 0) pastedCheer = true;
    // V110-A-idea The box takes MAX_CHARS * 2 and cuts the rest without a word.
    if (box && pasteCut(box.value.length, box.selectionEnd - box.selectionStart, pasted, MAX_CHARS * 2)) flash(`Cut to ${formatNumber(MAX_CHARS * 2)}.`);
    void up.onpaste(e);
  }
  $effect(() => {
    if (!text) pastedCheer = false;
  });

  const canChat = $derived(room.account !== null && accounts.can('sendChat', room.account));
  const cantChat = $derived.by(() => {
    const a = accounts.list.find((x) => x.userId === room.account);
    return a ? { kind: missingSignIn(a), account: a.userId } : null;
  });
  // V109-F81 Sends can't go out from a chat that isn't in: the box says so instead of taking a
  // line that only gets "Not connected yet." (the header names why and offers Reconnect).
  const out = $derived(['banned', 'noAnswer', 'refused', 'unavailable', 'authFailed'].includes(room.status));

  // V108-C40 Banned, timed out or warned here: the lock takes the box's place. Read at join,
  // after every reconnect and a moment after IRC says something (Twitch's read lags a bit).
  // svelte-ignore state_referenced_locally
  const standing = new Standing(() => room);
  const lock = $derived(canChat ? standing.lock : null);
  // V108-C40b The side buttons stay while locked; spending (points, Bits) says why it is off.
  const why = $derived(lockedWhy(lock));
  const standingKey = $derived(
    // V109-F80 A chat Twitch keeps from a banned account never joins: it reads all the same.
    canChat && (room.status === 'joined' || room.status === 'banned') && room.state.channelId
      ? `${room.account}:${room.state.channelId}`
      : '',
  );
  // V108-F57b The lock swaps the box out: a suggestion list goes with it, and the box gets
  // focus back when the lock ends, only if it had it (or nothing has it now).
  let locked = false;
  let hadFocus = false;
  let lockEl = $state<ReturnType<typeof ChatLock>>();
  let unlockNote = $state('');
  $effect.pre(() => {
    const now = !!lock;
    untrack(() => {
      if (now === locked) return;
      locked = now;
      if (now) {
        hadFocus = !!box && document.activeElement === box;
        suggest = null;
        argSeq++;
        unlockNote = '';
        // V108-F60b The box that had focus is gone: the lock's status takes it.
        if (hadFocus) void tick().then(() => lockEl?.focus());
      } else {
        unlockNote = 'You can chat again.';
        void tick().then(() => {
          if (refocusBox(hadFocus, !document.activeElement || document.activeElement === document.body)) box?.focus();
        });
      }
    });
  });
  // V108-F57e First of the three: on an account change its cleanup (stop) runs before the new read starts.
  $effect(() => {
    const a = canChat ? room.account : null;
    if (!a) return;
    standing.start();
    void standingIpc.watch(a, true).catch(() => {});
    const off = standingIpc.onChange((e) => standing.changed(e.channelId, e.account));
    return () => {
      void off.then((f) => f());
      void standingIpc.watch(a, false).catch(() => {});
      standing.stop();
    };
  });
  $effect(() => {
    // Untracked: the read must not follow every room state change.
    if (standingKey) untrack(() => void standing.load());
  });
  $effect(() => {
    if (!room.said) return;
    const t = setTimeout(() => void standing.load(), 1500);
    return () => clearTimeout(t);
  });
  // V107-B Cheering: same gate as power-ups.
  const canCheer = $derived(room.account !== null && accounts.can('powerUps', room.account));
  // svelte-ignore state_referenced_locally
  const cheers = new CheerBox(() => room.view);
  // V107-My The Bits button is drawn from what this channel last showed: a spot while the
  // room opens, gone only once Twitch says cheering is off.
  const bitsOff = $derived(cheers.info ? !cheers.info.enabled : btnMemo(room.login).bits === false);
  const bitsHold = $derived(room.account === null && btnMemo(room.login).bits === true);
  $effect(() => {
    if (!(room.view && canChat && canCheer)) return;
    const login = room.login;
    void cheers.load().then((fresh) => {
      if (fresh && cheers.info) remember(login, { bits: cheers.info.enabled });
    });
  });
  let askCheer = $state<CheerAsk | null>(null);
  // V107-N12a A /me line counts against 491, like the send.
  // V107-H9b A /me line that goes out as a cheer counts against 500, not 491.
  const length = $derived(sendLength(text, canCheer && !bitsOff && cheerTotal(text.trim(), isCheermote) > 0));
  const chars = $derived(length.chars);
  const MAX = $derived(length.max);
  const waitMs = $derived(room.state.waitUntil ? room.state.waitUntil - now : 0);
  // The room never changes for one box.
  // svelte-ignore state_referenced_locally
  const sources = new Sources(room);
  $effect(() => () => sources.dispose());

  // Ticks the countdown only while there's one to show.
  $effect(() => {
    if (!room.state.waitUntil || room.state.waitUntil <= Date.now()) return;
    const t = setInterval(() => {
      now = Date.now();
      if (now >= (room.state.waitUntil ?? 0)) clearInterval(t);
    }, 250);
    return () => clearInterval(t);
  });

  $effect(() => {
    if (replyTo) void tick().then(() => box?.focus());
  });

  // V113-07 Taking over the send drops a reply and puts the caret in the box; a reply started
  // while it is on ends it (a share can't be a reply).
  $effect(() => {
    if (!override) return;
    untrack(() => {
      replyTo = null;
      void tick().then(() => box?.focus());
    });
  });
  $effect(() => {
    if (replyTo) untrack(() => override?.cancel());
  });
  let overBusy = $state(false);

  /** V113-07 The box's text goes to the override, empty included; what was typed while it ran stays. */
  async function sendOver(o: SendOverride) {
    if (overBusy || !canChat || lock || out) return;
    const raw = text;
    const value = raw.trim();
    if ([...value].length > MAX_CHARS) return flash(`Too long: ${formatNumber(MAX_CHARS)} characters at most.`);
    overBusy = true;
    try {
      await o.run(expandShortcodes(value, await emojiShortcodes()));
      error = '';
      needs = null;
      text = leftOver(text, raw, value);
    } catch (e) {
      failWith(e);
    } finally {
      overBusy = false;
    }
  }

  // V1051-05 An emptied box drops the error it had.
  $effect(() => {
    if (!text) error = '';
  });

  // V107-N2d An error shows 4 s; a newer one gets its own 4 s (an older timer can't clear it).
  let errorTimer: ReturnType<typeof setTimeout> | undefined;
  function flash(m: string) {
    needs = null;
    error = m;
    clearTimeout(errorTimer);
    errorTimer = setTimeout(() => (error = ''), 4000);
  }

  /** V111-47 A command that needs a sign-in the account lacks shows the Add line, not a 4 s note:
   *  it stays until the text changes or a send works. */
  let needs = $state<TokenKind | null>(null);
  function failWith(e: unknown) {
    const kind = needsKind(rawError(e));
    if (!kind) return flash(errorText(e));
    clearTimeout(errorTimer);
    error = '';
    needs = kind;
  }
  $effect(() => {
    void text;
    needs = null;
  });

  /** Newest argument lookup; an older answer is dropped. */
  let argSeq = 0;

  function updateSuggest() {
    // V107-N1b Typing, pasting or a click ends a Tab cycle: its word range is out of date.
    cycle = null;
    listOpen = false;
    const caret = box?.selectionStart ?? text.length;
    const seq = ++argSeq;
    const arg = argAt(text, caret);
    if (arg) return void suggestArg(arg, caret, seq);
    const word = wordAt(text, caret);
    const command = commandAt(text, word);
    if (command !== null) return void suggestCommand(word, command, seq);
    const { items, arg: plus } = sources.list(word);
    suggest = items.length ? { word, items, index: 0, ...(plus && { arg: true }) } : null;
  }

  /** The commands this chat can run, asked once and kept (unless it failed or came back empty). */
  let commandNames: Promise<string[]> | null = null;

  /** A4 The first word after `/`: the commands that match. Enter still sends what's typed; Tab or
   * a click fills the name in. */
  async function suggestCommand(word: Word, typed: string, seq: number) {
    const view = room.view;
    if (!view) return void (suggest = null);
    // V110-F84 A failed or empty list isn't kept: the next keystroke asks again.
    const asked = (commandNames ??= chatIpc
      .commands(view)
      .then((l) => {
        if (!l.length && commandNames === asked) commandNames = null;
        return l;
      })
      .catch(() => {
        if (commandNames === asked) commandNames = null;
        return [] as string[];
      }));
    const names = await asked;
    if (seq !== argSeq) return;
    // V110-F86 Nothing typed yet: every command, the list scrolls.
    const found = typed ? commandMatches(typed, names, 12) : names.map((n) => `/${n}`);
    // V107 A command typed in full stays in the list, first, with its hint.
    const items = found.map((v): Item => ({ value: v, label: v, hint: commandHint(v.slice(1)) }));
    suggest = items.length ? { word, items, index: 0, arg: true } : null;
  }

  /** V1051-05 The same list as for emotes, for what `/combo `, `/paint ` and `/badge ` take. */
  async function suggestArg(arg: NonNullable<ReturnType<typeof argAt>>, caret: number, seq: number) {
    const view = room.view;
    const before = text;
    const names = view ? await chatIpc.commandArgs(view, arg.command, arg.sub).catch(() => []) : [];
    if (seq !== argSeq || text !== before) return;
    const word: Word = { start: arg.start, end: caret, text: text.slice(arg.start, caret) };
    const items = argMatches(arg, names, 12)
      // Typed in full already: nothing left to offer.
      .filter((v) => v !== word.text)
      .map((v): Item => ({ value: v, label: v.replace(/^["“]|["”]$/g, '') }));
    suggest = items.length ? { word, items, index: 0, arg: true } : null;
  }

  /** 1.40 Puts an emote or emoji at the caret, with spaces around it. */
  async function insertAtCaret(value: string) {
    const start = box?.selectionStart ?? text.length;
    const end = box?.selectionEnd ?? start;
    const before = text.slice(0, start);
    const after = text.slice(end);
    const lead = before && !before.endsWith(' ') ? ' ' : '';
    text = `${before}${lead}${value} ${after.replace(/^ /, '')}`;
    await tick();
    const caret = before.length + lead.length + value.length + 1;
    box?.setSelectionRange(caret, caret);
  }

  function focused() {
    sources.load();
  }

  /** V110-C01 Whether a send would go out now: signed in, allowed, in the chat and not locked. */
  export function canSend() {
    return canChat && !lock && !out;
  }

  /** V111-59 The box's text, for a menu entry's `$(input-text)` (Chatterino's {input.text}). */
  export function currentText(): string {
    return text;
  }

  /** Back to the box, e.g. after a pop-up closes. */
  export function focus() {
    box?.focus();
  }

  /** Puts `@login` in the box, from a name's menu. */
  export function mention(login: string) {
    box?.focus();
    void insertAtCaret(`@${login}`);
  }

  /** S7 Puts text at the caret, from a plugin's piece. */
  export function insertText(value: string) {
    box?.focus();
    void insertAtCaret(value);
  }

  /** M10 Replaces the box's text, caret at the end: `/warn login ` waits for the reason. */
  export async function prefill(value: string) {
    text = value;
    box?.focus();
    await tick();
    box?.setSelectionRange(value.length, value.length);
  }

  async function put(word: Word, value: string) {
    const next = insert(text, word, value);
    text = next.text;
    await tick();
    box?.setSelectionRange(next.caret, next.caret);
  }

  function accept(i = suggest?.index ?? 0) {
    if (!suggest) {
      cycleTo(i);
      cycle = null;
      return;
    }
    void put(suggest.word, suggest.items[i].value);
    suggest = null;
  }

  /** V108-MC Tab on the open list with the comma setting: the picked user gets the comma
   *  cycle a typed word gets ("@name," at once), further Tabs go to the other users. */
  function commaPick(): boolean {
    if (!suggest || !settings.v.chat.mentionComma || !startsMessage(text, suggest.word)) return false;
    const names = new Set(sources.chatters());
    const isUser = (v: string) => names.has(v.replace(/^@/, ''));
    const values = suggest.items.map((x) => x.value);
    const picked = values[suggest.index];
    const plan = commaStart([picked, ...values.filter((v) => v !== picked)], suggest.word.text, isUser);
    if (!plan) return false;
    const word = suggest.word;
    const first = commaValue(plan);
    suggest = null;
    void put(word, first);
    cycle = { word: { start: word.start, end: word.start + first.length, text: first }, items: plan.items, index: 0, comma: plan };
    return true;
  }

  /** V118-92 What shows while Tab goes through these: the carousel or the list, or nothing when no
   *  emote is among them. */
  function preview(items: readonly string[]): Pick<Cycle, 'emotes' | 'list'> {
    const all = new Map(sources.emotes().map((e) => [e.name, e]));
    const emotes = new Map(items.flatMap((v) => (all.has(v) ? [[v, all.get(v)!] as const] : [])));
    if (!emotes.size) return {};
    if (settings.v.chat.tabStyle === 'carousel') return { emotes };
    return { list: items.map((v) => ({ value: v, label: v, emote: emotes.get(v) })) };
  }

  /** V118-92 Tab in the open list: this one goes in the box, and the list stays for the next Tab. */
  function fill(index: number) {
    if (!suggest) return;
    const { word, items } = suggest;
    const list = $state.snapshot(items);
    suggest = null;
    cycle = { word, items: list.map((i) => i.value), index, list };
    cycleTo(index);
  }

  /** Another match of the running Tab cycle takes the word's place. */
  function cycleTo(index: number) {
    if (!cycle) return;
    const value = cycle.items[index];
    const word = cycle.word;
    void put(word, value);
    cycle.index = index;
    if (cycle.list && index >= SHOWN) listOpen = true;
    cycle.word = { start: word.start, end: word.start + value.length, text: value };
  }

  /** C6 Tab: complete the word, Tab again for the next match. Plugins' matches (S5) go first.
   * V1041-01 The first word after `/` completes to the commands this chat can use. */
  async function tabComplete(back: boolean) {
    if (cycle?.comma) {
      // V108-MC The first word of the message: the name gets its comma, then the other users.
      cycle.comma = commaStep(cycle.comma, back);
      const value = commaValue(cycle.comma);
      const word = cycle.word;
      void put(word, value);
      cycle.word = { start: word.start, end: word.start + value.length, text: value };
      return;
    }
    if (cycle) return cycleTo(wrap(cycle.index, back ? -1 : 1, cycle.items.length));
    const before = text;
    const caret = box?.selectionStart ?? text.length;
    const word = wordAt(text, caret);
    const bare = word.text.replace(/^@/, '');
    const command = commandAt(text, word);
    const arg = argAt(text, caret);
    // V1051-04 After /combo, /paint and /badge Tab completes the argument, not the word.
    const target: Word = arg ? { start: arg.start, end: caret, text: text.slice(arg.start, caret) } : word;
    if (asking) return;
    const view = room.view;
    const own = async (): Promise<string[]> => {
      if (command !== null) {
        if (!command || !view) return [];
        return commandMatches(command, await chatIpc.commands(view).catch(() => []));
      }
      if (!bare) return [];
      // V110-U71 Closest match first, the rest A-Z. V110-F86 After `@` only people.
      return tabNames(word.text, sources.emotes().map((e) => e.name), sources.people(), TAB_LIMIT, sources.mentioned());
    };
    const all = async () => {
      if (arg) {
        const names = view ? await chatIpc.commandArgs(view, arg.command, arg.sub).catch(() => []) : [];
        return argMatches(arg, names);
      }
      const fromPlugins =
        plugins.completes && view
          ? await pluginsIpc.complete(view, word.text, text, caret, word.start === 0).catch(() => null)
          : null;
      return [...(fromPlugins?.values ?? []), ...(fromPlugins?.hideOthers ? [] : await own())];
    };
    asking = true;
    const found = await all().finally(() => (asking = false));
    // The box changed while plugins or Rust thought about it.
    if (text !== before) return;
    let items = [...new Set(found)];
    // V109-F68 Typed out exactly (an emote or a name): the first Tab keeps it and adds the space.
    if (!arg && command === null) {
      const known = (v: string) =>
        sources.emotes().some((e) => e.name === v) || sources.chatters().includes(v.replace(/^@/, ''));
      items = keepExact(items, word.text, known);
    }
    // V108-MC "Mention users with a comma": only for the first word, never for a command.
    let comma: CommaPlan | undefined;
    if (settings.v.chat.mentionComma && !arg && command === null && startsMessage(text, word)) {
      const names = new Set(sources.chatters());
      // A name typed out in full isn't a match of itself: it still gets its comma.
      if (names.has(bare) && !items.some((v) => v.replace(/^@/, '').toLowerCase() === bare.toLowerCase())) items.unshift(word.text);
      comma = commaStart(items, word.text, (v) => names.has(v.replace(/^@/, ''))) ?? undefined;
    }
    if (!items.length) return;
    const first = comma ? commaValue(comma) : items[0];
    void put(target, first);
    cycle = { word: { start: target.start, end: target.start + first.length, text: first }, items, index: 0, comma, ...(!comma && !arg && command === null && preview(items)) };
    listOpen = false;
  }

  // P-01 The send path (plain, cheer, ask, Bits off) lives in cheerSend.ts.
  const chat = new ChatSend({
    cheer: (value, bits, confirmed, careful) => chatxIpc.cheer(room.view, value, bits, confirmed, careful),
    send: async (value, held) => {
      // V110-N17 `:flag_ch:` and other known `:name:` go out as the emoji.
      const action = await chatIpc.send(room.view, expandShortcodes(value, await emojiShortcodes()), replyTo?.id, held);
      if (action) onaction?.(action);
    },
    ask: (a) => (askCheer = a),
    asking: () => askCheer !== null,
    wentOut,
    balance: (b) => cheers.setBalance(b),
    // V107-H1c Bits went off here: the gem goes too.
    bitsOff: () => {
      const login = room.login;
      void cheers.load().then((fresh) => fresh && cheers.info && remember(login, { bits: cheers.info.enabled }));
    },
    ok: () => ((error = ''), (needs = null)),
    fail: failWith,
  });

  /** True once the line went out. `held`: a held Ctrl+Enter's repeat (V116-14). */
  async function send(keep: boolean, repeat = false, held?: Held): Promise<boolean> {
    const raw = text;
    const value = raw.trim();
    if (!value || !canChat || out || chat.busy) return false;
    // M11 A mod's `/pin <text>`: how long first, then send and pin.
    const pinned = pinText(value);
    if (pinned !== null && room.account && mods.role(room.account, room.login)) {
      askPin(room.account, value, pinned);
      return false;
    }
    // V107-B Without the GQL sign-in, Rust's plain send decides.
    const bits = canCheer ? cheerTotal(value, isCheermote) : 0;
    // V107-H1c Recalled means the Up line as it was, not a box that once held one.
    const recalled = recall >= 0 && sent[recall]?.trim() === value;
    return chat.submit({ raw, value, bits, keep, held }, repeat, pastedCheer || recalled);
  }

  // V116-14 Holding Ctrl+Enter repeats the line at the pace sends go out; Enter up stops it.
  const hold = new SendHold({
    send: (id, first) => send(true, !first, { id, first }),
    sendLast: () => void send(false, true),
    clear: () => {
      text = '';
      replyTo = null;
    },
    end: (id) => void chatIpc.holdEnd(room.view, id).catch(() => {}),
    ready: () => text.trim() !== '' && canChat && !out && !lock,
    now: () => performance.now(),
    later: (ms, fn) => {
      const t = setTimeout(fn, ms);
      return () => clearTimeout(t);
    },
    newId: () => crypto.getRandomValues(new Uint32Array(1))[0],
  });
  // Another chat in this box, or the room stops taking sends: the hold ends.
  $effect(() => {
    void room.view;
    return () => hold.stop();
  });
  $effect(() => {
    if (!canChat || out || lock) hold.stop();
  });
  $effect(() => {
    const blur = () => hold.stop();
    window.addEventListener('blur', blur);
    return () => window.removeEventListener('blur', blur);
  });

  /** A line (or cheer) went out: into the Up history; unless `keep`, the part that was sent
   *  leaves the box and text typed while it was sending stays. A plain send ends the reply
   *  (V107-H1e: a cheer kept it, so the next line went out as a reply); V110-C68 Ctrl+Enter
   *  keeps it too, so every repeat goes out as the same reply. */
  function wentOut(raw: string, value: string, keep: boolean) {
    sent = [value, ...sent.filter((s) => s !== value)].slice(0, HISTORY);
    saveDraft(key, text, sent);
    recall = -1;
    if (!keep) replyTo = null;
    // V108-F04 A command that ran leaves no suggestion over the chat (and drops a lookup still out).
    argSeq++;
    suggest = null;
    if (!keep) text = leftOver(text, raw, value);
  }

  /** V107-B The picker's cheer word goes into the box; the caret ends after it. */
  function pickCheer(prefix: string, amount: number) {
    text = setCheer(text, prefix, amount);
    void tick().then(() => {
      box?.focus();
      box?.setSelectionRange(text.length, text.length);
    });
  }

  /** M11 Escape keeps the text in the box. */
  function askPin(account: string, line: string, pinned: string) {
    const lengths = PIN_LENGTHS.flatMap((p) => (p.secs === null ? [] : [{ label: p.label, secs: p.secs }]));
    openMenuAt(
      { currentTarget: box ?? null },
      lengths.map((p) => ({ label: `Pin for ${p.label}`, icon: 'pin' as const, run: () => void pinSend(account, line, pinned, p.secs) })),
    );
  }

  async function pinSend(account: string, line: string, pinned: string, secs: number) {
    try {
      await modIpc.pinSend(account, room.login, pinned, secs);
      sent = [line, ...sent.filter((s) => s !== line)].slice(0, HISTORY);
      saveDraft(key, text, sent);
      recall = -1;
      text = '';
    } catch (e) {
      failWith(e);
    }
  }

  /** V110-F86 Typing stands in for the box's own events: the text first, then the list. */
  function oninput(e: Event) {
    const el = e.currentTarget as HTMLTextAreaElement;
    // A paste cut at maxlength can end in half an emoji.
    const fixed = dropLoneHigh(el.value);
    if (fixed !== el.value) el.value = fixed;
    if (fixed !== text) text = fixed;
    recall = syncRecall(recall, fixed, sent);
    updateSuggest();
  }

  /** V110-F86 The caret moved (arrows, Home, End, a selection): an open list is about another word now. */
  function moved() {
    if (suggest) updateSuggest();
  }
  function onkeyup(e: KeyboardEvent) {
    if (e.key === 'Enter') hold.enterUp();
    else if (e.key === 'Control') hold.ctrlUp();
    if (['ArrowLeft', 'ArrowRight', 'Home', 'End', 'PageUp', 'PageDown'].includes(e.key)) moved();
  }

  function onkeydown(e: KeyboardEvent) {
    // V108-F57 An Enter that confirms an IME candidate is not a send; V110-F86 neither is any
    // other key the IME is using (Tab, Escape, arrows).
    if (composing(e)) return;
    recall = syncRecall(recall, text, sent);
    // V118-92 In the list the arrows go on from Tab's pick; Escape closes only what shows.
    if (cycle?.list && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) {
      e.preventDefault();
      return cycleTo(wrap(cycle.index, e.key === 'ArrowDown' ? 1 : -1, cycle.items.length));
    }
    const showing = !!(cycle?.emotes || cycle?.list);
    if (e.key !== 'Tab' && e.key !== 'Shift') cycle = null;
    if (e.key === 'Escape' && showing) return e.preventDefault();
    if (suggest) {
      const k = suggestKey({ key: e.key, shift: e.shiftKey, ctrl: e.ctrlKey }, suggest.index, suggest.items.length, suggest.arg);
      if (k?.do === 'move') {
        e.preventDefault();
        suggest.index = k.index;
        if (k.index >= SHOWN) listOpen = true;
        return;
      }
      if (k?.do === 'fill') {
        e.preventDefault();
        if (!commaPick()) fill(k.index);
        return;
      }
      if (k?.do === 'pick') {
        e.preventDefault();
        accept();
        return;
      }
      if (k?.do === 'close') {
        e.preventDefault();
        suggest = null;
        return;
      }
    }
    if (e.key === 'Tab') {
      // Nothing to complete (empty box, space before the caret): focus moves on.
      if (!cycle && !tabTakes(text, box?.selectionStart ?? text.length)) return;
      e.preventDefault();
      void tabComplete(e.shiftKey);
    } else if (e.key === 'Enter') {
      e.preventDefault();
      if (hold.enterDown(e.ctrlKey, e.repeat, !override)) return;
      if (override) void sendOver(override);
      else void send(e.ctrlKey, e.repeat);
    } else if (e.key === 'Escape' && override) {
      override.cancel();
    } else if (e.key === 'Escape' && replyTo) {
      replyTo = null;
    } else if (e.key === 'Escape' && !askCheer) {
      box?.blur();
    } else if (e.key === 'ArrowUp' && upRecalls(text, recall, sent)) {
      e.preventDefault();
      recall = Math.min(recall + 1, sent.length - 1);
      text = sent[recall];
    } else if (e.key === 'ArrowDown' && recall >= 0) {
      e.preventDefault();
      recall -= 1;
      text = recall >= 0 ? sent[recall] : '';
    }
  }
</script>

<div class="input">
  {#if replyTo && !lock}
    <div class="reply-bar">
      <Icon name="reply" size={13} />
      <span>{#if replyTo.sender?.display}Replying to <b><bdi>@{shownName(replyTo.sender, settings.v.chat.names).name}</bdi></b>{:else}Replying to a message{/if}: {plainText(replyTo.body)}</span>
      <button aria-label="Cancel reply" onclick={() => (replyTo = null)}><Icon name="x" size={13} /></button>
    </div>
  {/if}
  {#if listing}
    <SuggestList id={listId} items={listing.items} index={listing.index} open={listOpen || !!listing.arg} onopen={() => (listOpen = true)} onpick={accept} anchor={row} />
  {:else if cycle?.emotes}
    <TabStrip items={cycle.items} index={cycle.index} emotes={cycle.emotes} anchor={row} onpick={cycleTo} />
  {/if}
  <span class="sr-only" role="status">{unlockNote}</span>
  <div class="row" class:locked={!!lock} bind:this={row}>
    {#snippet pointsBtn()}<span class="slot" data-out data-side="points"><RewardsMenu {room} locked={why} /></span>{/snippet}
    {#snippet bitsBtn()}{#if canChat && canCheer && !bitsOff}<span class="slot" data-out data-side="bits"><BitsButton {room} box={cheers} oninsert={pickCheer} locked={why} /></span>{/if}{/snippet}
    {#snippet identityBtn()}<!-- V107-Mk Badge, name color and smileys for this channel. -->
      {#if room.account && (accounts.can('badgePicker', room.account) || accounts.can('chatColor', room.account))}<span class="slot" data-in data-side="identity"><IdentityButton account={room.account} login={room.login} /></span>{/if}{/snippet}
    {#snippet emoteBtn()}<span class="slot" data-in data-side="emotes"><EmoteButton login={room.login} account={room.account} {room} oninsert={(v) => void insertAtCaret(v)} /></span>{/snippet}
    {#snippet quickBtn()}<span class="slot" data-in data-side="quick"><QuickReplies oninsert={insertText} /></span>{/snippet}
    {#if side.folded && canChat}
      <!-- Narrow chat: the buttons wait under "…", which lists them. -->
      <div class="fold">
        <div class="stash" bind:this={side.stash}>{@render pointsBtn()}{@render bitsBtn()}{@render identityBtn()}{@render emoteBtn()}{@render quickBtn()}</div>
        <button
          class="more"
          aria-label="More"
          aria-haspopup="menu"
          aria-expanded={side.expanded}
          use:tooltip={{ label: 'More', hint: 'Points, Bits, identity, emotes and quick replies.' }}
          onclick={side.open}
        >
          <Icon name="more" size={16} />
        </button>
      </div>
    {:else}
      {@render pointsBtn()}
      {@render bitsBtn()}
      {#if bitsHold && !(canChat && canCheer && !bitsOff)}<span class="hold" data-out aria-hidden="true"></span>{/if}
    {/if}
    {#if canChat}
      <div class="compose" class:locked={!!lock}>
      {#if lock}
        <ChatLock bind:this={lockEl} {lock} {standing} />
      {:else}
      <textarea
        bind:this={box}
        bind:value={text}
        use:autosize={text}
        rows="1"
        aria-label={override ? override.placeholder : replyTo ? 'Reply' : `Message #${room.login}`}
        maxlength={MAX_CHARS * 2}
        placeholder={out ? 'Not in this chat' : override ? override.placeholder : replyTo ? (side.folded ? 'Reply' : 'Write a reply') : side.folded ? 'Message' : `Message #${room.login}`}
        disabled={out}
        spellcheck={settings.v.chat.spellCheck}
        data-native-menu={settings.v.chat.spellCheck ? '' : undefined}
        dir="auto"
        role="combobox"
        aria-autocomplete="list"
        aria-expanded={!!listing}
        aria-controls={listing ? listId : undefined}
        aria-activedescendant={listing ? `${listId}-${listing.index}` : undefined}
        {oninput}
        {onkeyup}
        onselect={moved}
        onclick={updateSuggest}
        onfocus={focused}
        {onpaste}
        onblur={() => {
          suggest = null;
          cycle = null;
          hold.stop();
        }}
        {onkeydown}
      ></textarea>
      {#if waitMs > 0 || chars >= SHOW_COUNT}
        <div class="meta">
          {#if waitMs > 0}<span class="wait" data-tip="You can talk again then">{Math.ceil(waitMs / 1000)}s</span>{/if}
          {#if chars >= SHOW_COUNT}<span class="count" class:over={chars > MAX} class:near={chars > MAX - 50}>{formatNumber(chars)}/{MAX}</span>{/if}
        </div>
      {/if}
      {/if}
      <!-- V108-N20 -->
      <!-- 1.43 GIFs are a tab in the emote menu. -->
      {#if !side.folded}{@render quickBtn()}{@render identityBtn()}{@render emoteBtn()}{/if}
      </div>
      {#if override}
        <!-- V113-07 Shown even with the send button off: Enter does something else now. -->
        <IconButton
          icon={override.icon}
          label={override.label}
          hint="Enter"
          disabled={overBusy || !!lock || out}
          onclick={() => {
            if (override) void sendOver(override);
            box?.focus();
          }}
        />
      {:else if settings.v.chat.sendButton}
        <IconButton
          icon="send"
          label="Send"
          hint="Enter"
          disabled={!text.trim() || !!lock || out}
          onclick={() => {
            void send(false);
            box?.focus();
          }}
        />
      {/if}
    {:else if room.account && cantChat}
      <!-- V111-47 The sign-in it lacks is one click away. -->
      <div class="cant"><span>This account can’t chat yet.</span><NeedsSignIn kind={cantChat.kind} account={cantChat.account} /></div>
    {:else}
      <button class="signin" onclick={onsignin}>
        {accounts.list.length ? 'Pick an account to chat' : 'Sign in to chat'}
      </button>
    {/if}
  </div>
  <!-- V1051-05 Over the box, so the box never moves. -->
  {#if up.upload.status}<p class="note uploading" role="status">{up.upload.status}</p>{/if}
  {#if error}<p class="note error" role="alert">{error}</p>{/if}
  {#if needs}<p class="note act"><NeedsSignIn kind={needs} account={room.account} /></p>{/if}
  {#if askCheer}
    <CheerConfirm
      bits={askCheer.bits}
      text={askCheer.value}
      again={askCheer.again}
      onyes={() => {
        // Read before it's cleared: the block's values go with it.
        const a = askCheer!;
        askCheer = null;
        void chat.confirm(a);
      }}
      onno={() => (askCheer = null)}
    />
  {/if}
  {#if up.pending}
    <UploadConfirm
      host={up.pending.host}
      count={up.pending.count}
      pictures={up.pending.pictures}
      paths={up.pending.paths}
      names={up.pending.names}
      onyes={() => {
        const go = up.pending!.go;
        up.pending = null;
        go();
      }}
      onno={() => (up.pending = null)}
    />
  {/if}
</div>

<style>
  .input {
    position: relative;
    padding: 6px 8px 8px;
    border-top: 1px solid var(--border);
  }
  .row {
    display: flex;
    align-items: flex-end;
    gap: 2px;
  }
  /* V107-My Side buttons sit close; the box and Send keep a little air. */
  .row > :global(.icon-btn) {
    margin-left: 4px;
  }
  .row > .hold {
    flex: none;
    width: 30px;
    height: 34px;
  }
  .compose {
    margin-left: 4px;
  }
  /* The slots don't take part in the layout. */
  .slot {
    display: contents;
  }
  /* Narrow chat: one "…" button; the real buttons sit hidden in the same spot, so their
     pop-ups open from it. */
  .fold {
    position: relative;
    flex: none;
    width: 30px;
    height: 34px;
    margin-left: 4px;
    margin-bottom: 0;
  }
  .stash > .slot {
    position: absolute;
    inset: 0;
    display: block;
  }
  .stash > .slot > :global(*) > :global(button) {
    visibility: hidden;
  }
  .more {
    position: relative;
    z-index: 1;
    display: grid;
    place-items: center;
    width: 100%;
    height: 100%;
    padding: 0;
    background: none;
    border: 1px solid transparent;
    border-radius: var(--r-control);
    color: var(--muted);
  }
  .more:hover,
  .more[aria-expanded='true'] {
    background: var(--surface-hover);
    color: var(--text);
  }
  @container chat (max-width: 260px) {
    .row > .hold {
      width: 28px;
    }
  }
  /* The same box as the whisper box: the emote button inside, send outside. */
  .compose {
    flex: 1 1 0;
    min-width: 0;
    display: flex;
    align-items: flex-end;
    gap: 2px;
    padding-right: 2px;
    background: var(--surface);
    border: 1px solid var(--border-strong);
    border-radius: var(--r-surface);
  }
  /* V108-C40b The lock stands where the box did; the box's frame goes, the buttons keep their spots. */
  .compose.locked {
    background: none;
    border-color: transparent;
  }
  /* Same gap and padding as unlocked (the buttons stay put); a little air after the lock. */
  .compose.locked > :global(.lock) {
    margin-right: 2px;
  }
  .compose:not(.locked):focus-within {
    border-color: var(--accent-border);
  }
  /* Centred on a one-line box (34 px), like the emote button inside it. */
  .row > :global(.icon-btn) {
    margin-bottom: 2px;
  }
  /* V108-C40b Send keeps its spot while locked, unseen, so the buttons beside the lock never shift. */
  .row.locked > :global(.icon-btn) {
    visibility: hidden;
  }
  /* V117-09 The buttons inside the box stand in a strip as tall as one line of text (the font size
     changes it), at the bottom: centred on a one-line box, centred on the last line of a longer draft. */
  .compose {
    --line-box: max(32px, calc(var(--chat-size) * 1.45 + 12px));
  }
  .compose > .slot {
    display: flex;
    align-items: center;
    align-self: flex-end;
    height: var(--line-box);
  }
  .compose :global(.smile) {
    height: 30px;
  }
  .compose :global(.smile) {
    width: 30px;
  }
  textarea {
    flex: 1 1 0;
    min-width: 0;
    min-height: 32px;
    max-height: 96px;
    padding: 6px 10px;
    background: none;
    border: 0;
    outline: none;
    color: var(--text);
    resize: none;
    /* Height follows the text; the width is the row's, not the placeholder's. */
    field-sizing: content;
    overflow-x: hidden;
    font: var(--chat-size) / var(--lh) var(--emoji-box), var(--chat-font);
  }
  /* One line, cut with …, so a narrow chat doesn't get a two-line empty box. */
  textarea::placeholder {
    color: var(--dim);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  /* V105-11: the counter is a flex item after the text, so the text ends before it and
     can never run under it. */
  .meta {
    flex: none;
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    align-self: flex-end;
    justify-content: flex-end;
    min-height: 32px;
    padding: 0 4px 7px;
    pointer-events: none;
    font: 600 0.68rem/1.2 var(--font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--dim);
    white-space: nowrap;
  }
  .meta .wait {
    color: var(--yellow);
  }
  .count.near {
    color: var(--yellow);
  }
  .count.over {
    color: var(--red);
  }
  .cant {
    display: flex;
    flex: 1;
    flex-wrap: wrap;
    align-items: center;
    justify-content: center;
    gap: 6px 10px;
    min-height: 34px;
    padding: 2px 8px;
    background: var(--surface);
    border: 1px dashed var(--border-strong);
    border-radius: var(--r-control);
    color: var(--muted);
    font-size: var(--text-sub);
  }
  .signin {
    flex: 1;
    height: 34px;
    background: var(--surface);
    border: 1px dashed var(--border-strong);
    border-radius: var(--r-control);
    color: var(--muted);
  }
  .signin:hover {
    color: var(--text);
    border-color: var(--accent-border);
  }
  .reply-bar {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-bottom: 6px;
    color: var(--dim);
    font-size: 0.8rem;
  }
  .reply-bar span {
    flex: 1;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .reply-bar button {
    position: relative;
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    padding: 0;
    background: none;
    border: 0;
    color: var(--dim);
  }
  .reply-bar button::before {
    content: "";
    position: absolute;
    inset: -1px;
  }
  .reply-bar button:hover {
    color: var(--text);
  }
  .note {
    position: absolute;
    right: 8px;
    bottom: calc(100% + 4px);
    left: 8px;
    z-index: var(--z-panel);
    width: fit-content;
    max-width: calc(100% - 16px);
    margin: 0;
    padding: 4px 9px;
    background: var(--elevated);
    border: 1px solid var(--border-strong);
    border-radius: var(--r-control);
    box-shadow: var(--shadow-pop);
    font-size: 0.8rem;
    pointer-events: none;
  }
  .act {
    pointer-events: auto;
  }
  .uploading {
    color: var(--muted);
  }
  .error {
    color: var(--red);
  }
</style>
