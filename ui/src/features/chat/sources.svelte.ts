// C6 What the message box suggests from: recent chatters, emotes you can use here
// (1.40) and ones seen in chat, emoji (E1), and chat bot commands (C13). Loaded once the
// box is focused.

import type { EmoteMenu } from '../../ipc/bindings/EmoteMenu';
import type { BotCommand } from '../../ipc/bindings/BotCommand';
import { emotesIpc } from '../../ipc/emotes';
import { emojiGroups, findEmoji, type EmojiGroup } from '../emotes/emoji';
import { completionEmotes, goneKeys } from '../emotes/owned';
import { providerRank } from '../emotes/priority';
import { usable } from '../emotes/menu';
import { emoteMenu, onMenuStale } from '../emotes/menus';
import { MenuSlot } from './menuSlot';
import type { Word } from './completion';
import { settings } from '../../lib/settings.svelte';
import { matchPeople, mentionName, mentionRank, type Person } from './people';
import type { ChatRoom } from './room.svelte';
import { commandItems, emoteItems, seenEmotes, type EmoteName, type Item, viewerLevel } from './suggestions';
import type { ChatMessage } from '../../ipc/bindings/ChatMessage';
import { plusCompletions } from '../emotes/plus';

/** V118-92 Matches the `:` list holds; all of them can be scrolled to. */
const LIST_LIMIT = 300;

export class Sources {
  /** V113-33 Emotes removed live; a chat line that used one doesn't bring it back. */
  private gone = new Set<string>();
  private readonly slot = new MenuSlot<EmoteMenu>(
    () => emoteMenu(this.room.login, this.room.account),
    (was, now) => {
      const back = usable(now);
      for (const k of this.gone) if (back.has(k)) this.gone.delete(k);
      for (const k of goneKeys(was, now)) this.gone.add(k);
    },
  );
  private off: (() => void) | null = null;
  private emoji: EmojiGroup[] | null = null;
  private commands: BotCommand[] | null = null;
  private loading = false;
  /** V114 Emotes seen in the lines, worked out once per batch of lines, not per keystroke. */
  private seen: { lines: readonly ChatMessage[]; emotes: EmoteName[] } | null = null;

  constructor(private readonly room: ChatRoom) {}

  /** V113-33 Emotes added or removed live: ask for the menu again, no reopening needed. */
  dispose() {
    this.off?.();
    this.off = null;
  }

  load() {
    this.slot.load();
    this.off ??= onMenuStale((l) => {
      if (!l || l === this.room.login) this.slot.invalidate();
    });
    if (this.loading) return;
    this.loading = true;
    const { login } = this.room;
    void emojiGroups()
      .then((g) => (this.emoji = g))
      .catch(() => {});
    emotesIpc
      .botCommands(login)
      .then((c) => (this.commands = c))
      .catch(() => (this.commands = []));
  }

  /** V111-41 Who you mention most, by lowercase login (lower is more). */
  mentioned(): Map<string, number> {
    return mentionRank(settings.v.emotes.mentions ?? []);
  }

  /** Recent chatters, newest first. V110-F86 `name` is what a mention says: the login for a localized display name. */
  people(): Person[] {
    const out: Person[] = [];
    const seen = new Set<string>();
    const messages = this.room.messages;
    for (let i = messages.length - 1; i >= 0 && out.length < 500; i--) {
      const s = messages[i].sender;
      if (s && !seen.has(s.id)) {
        seen.add(s.id);
        out.push({ name: mentionName(s.display, s.login), display: s.display });
      }
    }
    // V111-41 People you mention often can be completed before they've talked here.
    const here = new Set(out.map((p) => p.name.toLowerCase()));
    for (const m of settings.v.emotes.mentions ?? []) {
      if (!here.has(m.login)) out.push({ name: m.login, display: m.login });
    }
    return out;
  }

  /** The names a mention can say, newest first. */
  chatters(): string[] {
    return this.people().map((p) => p.name);
  }

  /** Usable emotes plus ones seen in this chat (V107-F10: seen Twitch emotes only when yours). */
  emotes(): EmoteName[] {
    const lines = this.room.messages;
    if (this.seen?.lines !== lines) this.seen = { lines, emotes: seenEmotes(lines) };
    return completionEmotes(this.slot.value, this.seen.emotes, this.gone);
  }

  /** Suggestions for the word at the caret. */
  items(word: Word): Item[] {
    return this.list(word).items;
  }

  /** The suggestions. `arg`: Enter sends what is typed, Tab or a click fills. */
  list(word: Word): { items: Item[]; arg?: boolean } {
    if (word.text.startsWith('@') && word.text.length >= 2) {
      return { items: matchPeople(word.text.slice(1), this.people(), 8, this.mentioned()).map((n) => ({ value: `@${n}`, label: `@${n}` })) };
    }
    if (word.text.startsWith(':') && word.text.length >= 3) {
      const q = word.text.slice(1).replace(/:$/, '');
      const found = this.emoji ? findEmoji(this.emoji, q, LIST_LIMIT).map((e) => ({ char: e.char, name: e.names[0] })) : [];
      return { items: emoteItems(q, this.emotes(), found, LIST_LIMIT, providerRank()) };
    }
    // V114-43 After `Name+`: cyex.tv's modifier codes, with their names. Enter still sends, Tab
    // or a click fills (`arg`), so a finished `KEKW+w` goes out as typed.
    if (/^[^@:!+][^+]*\+/.test(word.text)) {
      const emotes = new Map(this.emotes().map((e) => [e.name, e]));
      const base = emotes.get(word.text.slice(0, word.text.indexOf('+')));
      const items = plusCompletions(word.text, (n) => emotes.has(n)).map((c) => ({
        value: c.word,
        label: c.word,
        hint: c.name,
        ...(base && { emote: { provider: base.provider, id: base.id, animated: base.animated } }),
      }));
      return { items, arg: true };
    }
    if (word.start === 0 && word.text.startsWith('!') && word.text.length >= 2 && this.commands) {
      const own = this.room.state.own;
      const sub = own?.badges.some((b) => b.set === 'subscriber' || b.set === 'founder') ?? false;
      return { items: commandItems(word.text, this.commands, viewerLevel(own ? { ...own, sub } : null)) };
    }
    return { items: [] };
  }
}
