// V107-B The chat box's send path (P-01): a line with a cheer word of this channel goes to
// Rust as a cheer, never as text. Rust asks (threshold, the same cheer again, pasted or
// recalled) or, with Bits off, says it's plain chat. Everything else is a plain send.

import type { CheerSent } from '../../ipc/bindings/CheerSent';

/** One Enter: what the box held, trimmed, and its cheer total (0: plain chat). */
export interface Line {
  raw: string;
  value: string;
  bits: number;
  /** Ctrl+Enter: the text stays for sending again. */
  keep: boolean;
  /** V116-14 A line of a held Ctrl+Enter: after the `first`, Rust drops one if the keys come up first. */
  held?: Held;
}

/** A cheer waiting for "Spend N Bits?". `again`: the same one just went out. */
export interface CheerAsk extends Line {
  again: boolean;
}

export interface Held {
  id: number;
  first: boolean;
}

export interface SendPorts {
  cheer(value: string, bits: number, confirmed: boolean, careful: boolean): Promise<CheerSent>;
  /** Plain chat; resolves once it went out (and its UI action ran). `held`: see {@link Line}. */
  send(value: string, held?: Held): Promise<void>;
  /** Shows "Spend N Bits?". */
  ask(a: CheerAsk): void;
  /** A "Spend N Bits?" is open. */
  asking(): boolean;
  /** Into the Up history, the reply chip goes, the sent part leaves the box unless `keep`. */
  wentOut(raw: string, value: string, keep: boolean): void;
  balance(bits: number | null): void;
  /** Bits went off here: the gem goes too. */
  bitsOff(): void;
  /** Clears the box's error. */
  ok(): void;
  fail(e: unknown): void;
}

export class ChatSend {
  #busy = false;
  #p: SendPorts;

  constructor(p: SendPorts) {
    this.#p = p;
  }

  /** A line or cheer is on its way: a second Enter doesn't send twice. */
  get busy() {
    return this.#busy;
  }

  /** Enter. `repeat`: a held key, which never cheers. `careful`: pasted or recalled, so Rust asks.
   *  True once the line went out (V116-14: a held Ctrl+Enter goes on only then). */
  submit(line: Line, repeat = false, careful = false): Promise<boolean> {
    if (this.#busy) return Promise.resolve(false);
    if (line.bits > 0) {
      if (repeat || this.#p.asking()) return Promise.resolve(false);
      return this.#cheer({ ...line, again: false }, false, careful);
    }
    return this.#plain(line);
  }

  /** "Spend N Bits?" said yes. */
  confirm(a: CheerAsk): Promise<boolean> {
    return this.#cheer(a, true, false);
  }

  async #plain({ raw, value, keep, held }: Line): Promise<boolean> {
    this.#busy = true;
    try {
      await this.#p.send(value, held);
      this.#p.ok();
      this.#p.wentOut(raw, value, keep);
      return true;
    } catch (e) {
      this.#p.fail(e);
      return false;
    } finally {
      this.#busy = false;
    }
  }

  async #cheer(a: CheerAsk, confirmed: boolean, careful: boolean): Promise<boolean> {
    if (this.#busy) return false;
    this.#busy = true;
    /** Bits are off here: it's plain chat. */
    let asText = false;
    let done = false;
    try {
      const r = await this.#p.cheer(a.value, a.bits, confirmed, careful);
      if (r.kind === 'ask') {
        this.#p.ok();
        this.#p.ask({ ...a, again: r.again });
        return false;
      }
      asText = r.kind === 'text';
      if (asText) this.#p.bitsOff();
      if (r.kind === 'done') {
        this.#p.balance(r.balance);
        this.#p.ok();
        this.#p.wentOut(a.raw, a.value, a.keep);
        done = true;
      }
    } catch (e) {
      this.#p.fail(e);
    } finally {
      this.#busy = false;
    }
    return asText ? this.#plain(a) : done;
  }
}

/** What stays in the box after `raw` went out while more was typed. */
export function leftOver(box: string, raw: string, value: string): string {
  if (box.trim() === value) return '';
  if (box.startsWith(raw)) return box.slice(raw.length).trimStart();
  return box;
}
