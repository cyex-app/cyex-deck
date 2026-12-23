// One open chat view: the messages it shows and the room's state, kept in sync with
// Rust through batched events (1.8). Rust does the parsing; this only applies results.

import { chatIpc } from '../../ipc/chat';
import type { ChatMessage } from '../../ipc/bindings/ChatMessage';
import type { ConnStatus } from '../../ipc/bindings/ConnStatus';
import type { Pinned } from '../../ipc/bindings/Pinned';
import type { RoomEvent } from '../../ipc/bindings/RoomEvent';
import type { RoomState } from '../../ipc/bindings/RoomState';
import type { Said } from './chatLock';
import { settings } from '../../lib/settings.svelte';
import { CappedMap } from '../../lib/capped';
import { errorText } from '../../lib/errors';
import { step } from '../../lib/steps';
import { markGone, markOld } from './gone';
import { nextPiece, prepend } from './historyDrip';
import { OlderLines } from './olderLines';
import { aboveCut, Batch, capLines } from './roomLines';

/** V101-02 Lines kept on screen, as set; older ones drop off the top. Rust keeps as many
 * per room, at least 500. V108-C01 Hidden rooms keep their whole scrollback too, under one
 * global budget (150.000 lines over hidden and parked rooms); a closed tab's room is parked
 * and comes back with its lines when reopened, the missed span filled in by a `gap` event.
 * Only a room the budget shrank opens short; its older lines follow in a `history` event
 * and go on screen 25 per frame (historyDrip.ts). */
const maxLines = () => settings.v.chat?.scrollback ?? 1000;

/** C5 Last message seen per tile, for the last-read line after switching tabs. L1 Capped:
 *  closed tiles never come back. */
export const readMarks = new CappedMap<string, string>(300);

/** V114 Where a room's Channel hands its batches. The Channel's callback holds only this, so a
 *  closed room isn't kept alive by it: close() points it at nothing. */
type Sink = { fn: (events: RoomEvent[]) => void };

/** Made outside the class so the closure holds the sink alone, not the room. */
const relay = (sink: Sink) => (events: RoomEvent[]) => sink.fn(events);

const EMPTY_STATE: RoomState = {
  channelId: null,
  slow: 0,
  followersOnly: null,
  subsOnly: false,
  emoteOnly: false,
  unique: false,
  own: null,
  waitUntil: null,
};

export class ChatRoom {
  /** Replaced, never mutated, so the list re-renders cheaply. */
  messages = $state.raw<ChatMessage[]>([]);
  state = $state.raw<RoomState>(EMPTY_STATE);
  status = $state<ConnStatus>('connecting');
  pinned = $state.raw<Pinned | null>(null);
  /** V103-04 The pin was read: a null `pinned` means nothing is pinned, not "not yet". */
  pinKnown = $state(false);
  /** The account reading this chat, `null` when anonymous. */
  account = $state<string | null>(null);
  error = $state('');
  /** V108-C40 What IRC last said about this account here (own ban, timeout, warning). */
  said = $state.raw<Said | null>(null);
  /** V108-N12 Shared Chat: draw only this channel's lines. View state; the lines stay here. */
  onlyHere = $state(false);
  /** Set once Rust opened the view; effects can wait on it (V101-13). */
  view = $state(0);
  closed = false;
  /** Batches that arrive before the snapshot; applied right after it. */
  private early: RoomEvent[][] | null = [];
  /** V107-M1 History not on screen yet, drawn a piece per frame. */
  private later: ChatMessage[][] = [];
  private frame = 0;
  /** V114 The id of every line in `messages`, kept in step with it (roomLines.ts). */
  private ids = new Set<string>();
  /** V114-M42 Older lines still on their way after the open (olderLines.ts). */
  readonly older = new OlderLines();
  private sink: Sink = { fn: (events) => (this.early ? this.early.push(events) : this.apply(events)) };

  /** `only`: V109-C01 a view of part of the room (a reply thread) keeps just the lines it
   *  accepts; edits and deletes only touch lines already kept. */
  constructor(
    readonly login: string,
    private readonly only?: (m: ChatMessage) => boolean,
  ) {}

  private keep(list: ChatMessage[]): ChatMessage[] {
    return this.only ? list.filter(this.only) : list;
  }

  /** `filters`: F3 filter ids. `follows`: a view's own chat (V103-22). */
  async open(account: string | null, filters: string[] = [], follows = false): Promise<void> {
    try {
      const opened = await chatIpc.open(this.login, account, filters, relay(this.sink), follows);
      if (this.closed) {
        void chatIpc.close(opened.view);
        return;
      }
      this.view = opened.view;
      this.account = opened.account;
      const s = opened.snapshot;
      const all = this.keep(s.messages);
      const list = all.length > maxLines() ? all.slice(-maxLines()) : all;
      this.ids.clear();
      for (const m of list) this.ids.add(m.id);
      this.messages = list;
      this.state = s.state;
      this.status = s.status;
      this.pinned = s.pinned;
      this.pinKnown = s.pinKnown;
      // V114-M42 How many older lines follow as history (an answer without the field: none).
      this.older.expect('olderPending' in opened ? Number(opened.olderPending) || 0 : 0);
      const early = this.early ?? [];
      this.early = null;
      for (const events of early) this.apply(events);
    } catch (e) {
      this.error = errorText(e);
      this.older.arrived();
    }
  }

  /** V114 Rust drops its end of the Channel on chat_close, which unregisters the callback here
   *  (tauri 2.12 sends `end` when the last clone drops); the sink goes quiet at once meanwhile. */
  close(): void {
    this.closed = true;
    this.sink.fn = () => {};
    if (this.frame) cancelAnimationFrame(this.frame);
    this.frame = 0;
    this.later = [];
    this.early = null;
    this.ids.clear();
    this.older.arrived();
    if (this.view) void chatIpc.close(this.view);
  }

  /** V116-01 What Rust last heard about this view being out of sight; a view opens on screen. */
  private away = false;

  /** V116-01 The view's tab went out of sight (asleep, playing out of sight) or came back: Rust
   *  lights the tab for lines nobody sees. Said once per change, after the view opened. */
  setAway(away: boolean): void {
    if (!this.view || this.closed || away === this.away) return;
    this.away = away;
    chatIpc.away(this.view, away).catch(() => {});
  }

  find(id: string): ChatMessage | undefined {
    return this.ids.has(id) ? this.messages.find((m) => m.id === id) : undefined;
  }

  /** V114 A jump to a line still queued as history (a chat that just opened gets its older lines
   *  that way): all of it goes in now. True when the line is in the chat. */
  reveal(id: string): boolean {
    if (this.ids.has(id)) return true;
    if (!this.later.some((c) => c.some((m) => m.id === id))) return false;
    this.flushLater();
    return this.ids.has(id);
  }

  apply(events: RoomEvent[]): void {
    step('batch', events.length, this.messages.length);
    const batch = new Batch(this.messages, this.ids);
    let history = false;
    const later = (fn: (m: ChatMessage) => ChatMessage | null) => {
      if (this.later.length) this.later = this.later.map((c) => c.map((m) => fn(m) ?? m));
    };
    const edit = (fn: (m: ChatMessage) => ChatMessage | null, id?: string) => {
      batch.edit(fn, id);
      later(fn);
    };
    for (const e of events) {
      switch (e.type) {
        case 'message':
          if (this.only && !this.only(e.message)) break;
          batch.add(e.message);
          break;
        case 'update':
          edit((m) => (m.id === e.message.id ? e.message : null), e.message.id);
          break;
        case 'delete':
          edit((m) => (m.id === e.id ? markGone(m, e.gone) : null), e.id);
          break;
        case 'clearUser':
          edit((m) => (!m.notice && m.sender?.id === e.userId ? markGone(m, e.gone) : null));
          break;
        // S14 A plugin took its line back, or emptied the chat on screen.
        case 'remove':
          batch.remove(e.id);
          if (this.later.length) this.later = this.later.map((c) => c.filter((m) => m.id !== e.id));
          break;
        case 'wipe':
          batch.wipe();
          this.later = [];
          break;
        case 'history':
          this.later.push(this.keep(e.messages).slice());
          history = true;
          // V114-M42 Rust sends the open's older lines as the first history event on this view.
          this.older.arrived();
          break;
        case 'gap':
          batch.merge(this.keep(e.messages));
          break;
        case 'pinned':
          this.pinned = e.pin;
          this.pinKnown = true;
          break;
        case 'state':
          this.state = e.state;
          break;
        case 'status':
          this.status = e.status;
          break;
        case 'restricted':
          this.said = { how: e.how, at: Date.now() };
          break;
        // V110-F88 A mod's /clear: the room sends the notice line right after as a 'message'; the
        // lines on screen stay (only 'wipe' empties the list). V110-A24 They go grey like history lines.
        case 'cleared':
          edit(markOld);
          break;
        default: {
          // A new RoomEvent variant fails to compile here until it is handled.
          const unhandled: never = e;
          void unhandled;
        }
      }
    }
    if (batch.changed) this.set(batch.list, true);
    // After the set: a hidden window drips at once, and must not be overwritten by `list`.
    if (history) this.drip();
  }

  /** V110-F93 Lines cut off the front by the scrollback, a running total (the scroll pill counts with it). */
  dropped = 0;
  /** V114-M44 History lines put above so far: older lines, not ones that came in (the pill leaves them out). */
  above = 0;

  /** `owned`: a copy made for this change (cut in place). */
  private set(list: ChatMessage[], owned: boolean): void {
    const r = capLines(list, this.ids, maxLines(), owned);
    this.dropped += r.cut;
    this.messages = r.list;
  }

  /** `piece` above the lines, its ids noted. */
  private putAbove(piece: ChatMessage[]): void {
    const before = this.messages.length;
    const list = prepend(this.messages, piece, this.ids);
    if (list === this.messages) return;
    const added = list.length - before;
    const r = capLines(list, this.ids, maxLines(), true);
    // V114-M44 History that didn't fit was never on screen: it isn't a line that left.
    const n = aboveCut(added, r.cut);
    this.dropped += n.dropped;
    this.above += n.above;
    this.messages = r.list;
  }

  /** Everything queued goes in now, a chunk at a time (a hidden window, or a jump to a queued line). */
  private flushLater(): void {
    if (this.frame) cancelAnimationFrame(this.frame);
    this.frame = 0;
    while (this.later.length && this.messages.length < maxLines()) {
      const piece = nextPiece(this.later, Infinity);
      if (piece.length) this.putAbove(piece);
    }
    this.later = [];
  }

  /** V107-M1 One piece of queued history per frame, so a refill never draws 100 lines at once. */
  private drip(): void {
    if (this.closed) return;
    // L2 Frames don't run in a hidden window: the queue would wait there. Nothing is drawn, so all of it goes in at once.
    if (typeof document !== 'undefined' && document.hidden) return this.flushLater();
    if (this.frame) return;
    this.frame = requestAnimationFrame(() => {
      this.frame = 0;
      // Full already: older lines would only drop off again.
      if (this.messages.length >= maxLines()) this.later = [];
      const piece = nextPiece(this.later);
      step('history', piece.length, this.later.length);
      if (piece.length) this.putAbove(piece);
      if (this.later.length) this.drip();
    });
  }
}
