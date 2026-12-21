// V116-14 Holding Ctrl+Enter sends the box's line again and again: the keydown sends at once,
// then one repeat at a time, the next only once the last was written. V117-24 It feels like the
// key repeat it replaced: a RAMP_MS pause after the first line, then a line every REPEAT_MS (V117-31 100 ms)
// where Twitch lets them through (mods, VIPs, the broadcaster; Rust's window stops it at 99 in
// 30 s). A normal chatter's repeats wait for Rust's pacer, about one a second. Key-repeat events
// never send. Enter up stops it at once and drops a repeat still waiting for its turn; Ctrl up
// first sends the line one last time and clears the box.

/** Pause before the first repeat, as the keyboard's own repeat delay. */
export const RAMP_MS = 500;
/** Then a repeat this often. V117-31 Ten a second, as Chatterino sends for mods: our own line shows
 *  once Twitch hands it back, so at 30 a second about 5 lines still showed up after Enter came up. */
export const REPEAT_MS = 100;

export interface HoldPorts {
  /** One send of the box's line, keeping it, as part of hold `id`. `first`: the keydown's own,
   *  never taken back (it starts the hold's refusal count); Rust may drop the rest. True: it went out. */
  send(id: number, first: boolean): Promise<boolean>;
  /** Ctrl came up between sends: the line once more as a plain send, which clears the box. */
  sendLast(): void;
  /** Ctrl came up while a repeat was on its way: it is the last one; the box clears. */
  clear(): void;
  /** The hold ended: a repeat of `id` still waiting for its turn stays home. */
  end(id: number): void;
  /** Something to send, and the room takes it. */
  ready(): boolean;
  now(): number;
  /** Runs `fn` after `ms`; the returned function cancels it. */
  later(ms: number, fn: () => void): () => void;
  newId(): number;
}

/** `spent`: Enter is still down but the hold is over; its repeats do nothing until it comes up. */
type Phase = 'idle' | 'holding' | 'spent';

export class SendHold {
  #p: HoldPorts;
  #phase: Phase = 'idle';
  #id = 0;
  /** A send of this hold is on its way. */
  #busy = false;
  /** The hold whose send on its way is the last one: the box clears when it went out. */
  #lastOf: number | null = null;
  #startedAt = 0;
  #timer: (() => void) | null = null;

  constructor(p: HoldPorts) {
    this.#p = p;
  }

  get holding() {
    return this.#phase === 'holding';
  }

  /** Enter down. True: the hold took it, so the box does nothing else with it. */
  enterDown(ctrl: boolean, repeat: boolean, canStart = true): boolean {
    if (this.#phase === 'holding') {
      // Ctrl came up without its keyup reaching the box.
      if (!ctrl) this.ctrlUp();
      return true;
    }
    if (this.#phase === 'spent') return true;
    if (!ctrl) return false;
    // A repeat never starts a hold (the hold that had these keys already ended).
    if (repeat) return true;
    if (!canStart || !this.#p.ready()) return false;
    this.#phase = 'holding';
    this.#id = this.#p.newId();
    void this.#fire(true);
    return true;
  }

  /** Enter up: nothing more goes out. */
  enterUp() {
    if (this.#phase === 'holding') this.#end();
    this.#phase = 'idle';
  }

  /** Ctrl up while Enter is down: the line goes once more, the box clears, and the hold ends. */
  ctrlUp() {
    if (this.#phase !== 'holding') return;
    this.#phase = 'spent';
    this.#stopTimer();
    if (this.#busy) this.#lastOf = this.#id;
    else this.#p.sendLast();
  }

  /** The box lost the keys (window or box blurred, another chat, the room can't take sends). */
  stop() {
    if (this.#phase === 'holding') this.#end();
    this.#phase = 'idle';
  }

  #end() {
    this.#stopTimer();
    this.#p.end(this.#id);
  }

  #stopTimer() {
    this.#timer?.();
    this.#timer = null;
  }

  async #fire(first: boolean) {
    this.#timer = null;
    if (this.#phase !== 'holding') return;
    if (!this.#p.ready()) return this.#spend();
    const id = this.#id;
    this.#busy = true;
    this.#startedAt = this.#p.now();
    const ok = await this.#p.send(id, first);
    this.#busy = false;
    if (this.#lastOf === id) {
      this.#lastOf = null;
      if (ok) this.#p.clear();
      return;
    }
    if (id !== this.#id || this.#phase !== 'holding') return;
    // An error says why in the box; don't hammer.
    if (!ok) return this.#spend();
    const wait = Math.max(0, (first ? RAMP_MS : REPEAT_MS) - (this.#p.now() - this.#startedAt));
    this.#timer = this.#p.later(wait, () => void this.#fire(false));
  }

  /** Over before Enter came up. */
  #spend() {
    this.#end();
    this.#phase = 'spent';
  }
}
