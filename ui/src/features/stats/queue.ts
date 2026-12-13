// V115-ST3 The window's watch queue: collects what its players counted and sends it to Rust.
// One timeout, and only while something counts or waits to go: a minute while a piece is
// open, 5 s after the last one stops. At most one call a minute, plus one when counting stops,
// plus one when the window hides or goes. Nothing runs while nothing plays. A send Rust
// couldn't save comes back for the next one, twice at most.

export const TICK_MS = 60_000;
export const SETTLE_MS = 5_000;
/** A failed send is tried again this often, then let go. */
export const MAX_RETRIES = 2;
/** Unsent pieces kept at most while sends fail; the oldest go first. */
export const MAX_BUFFER = 256;

export interface Source<R> {
  /** A piece is open now. */
  readonly counting: boolean;
  /** Closed pieces wait to be sent. */
  readonly pending: boolean;
  /** Everything ready, with an open piece split at `now`. */
  take(now: number): R[];
}

export interface QueueDeps<R> {
  now(): number;
  setTimeout(f: () => void, ms: number): unknown;
  clearTimeout(handle: unknown): void;
  /** `last`: the window goes, this is its last send (sent even when empty). A promise that
   *  rejects: not saved, the batch comes back. */
  send(batch: R[], last: boolean): void | Promise<unknown>;
  /** The queue has sources or unsent pieces (true) or is idle (false): the window listens for
   *  pagehide and the like only meanwhile. */
  active?(on: boolean): void;
}

export class Queue<R> {
  private sources = new Set<Source<R>>();
  private buffer: R[] = [];
  private timer: unknown = null;
  private due = 0;
  private lastSend = -Infinity;
  private wasActive = false;
  private retries = 0;
  /** The window goes: a player stopping now sends at once, not after the 5 s. */
  private closing = false;
  private deps: QueueDeps<R>;

  constructor(deps: QueueDeps<R>) {
    this.deps = deps;
  }

  /** The timer is armed (tests). */
  get armed(): boolean {
    return this.timer !== null;
  }

  register(src: Source<R>): () => void {
    this.sources.add(src);
    this.changed();
    return () => {
      if (!this.sources.delete(src)) return;
      this.buffer.push(...src.take(this.deps.now()));
      if (this.closing) this.flushNow();
      else this.changed();
    };
  }

  private anyOpen(): boolean {
    for (const s of this.sources) if (s.counting) return true;
    return false;
  }

  private anyPending(): boolean {
    if (this.buffer.length) return true;
    for (const s of this.sources) if (s.pending) return true;
    return false;
  }

  private arm(at: number): void {
    if (this.timer !== null) {
      if (at >= this.due) return;
      this.deps.clearTimeout(this.timer);
    }
    this.due = at;
    this.timer = this.deps.setTimeout(() => this.fire(), Math.max(0, at - this.deps.now()));
  }

  private disarm(): void {
    if (this.timer !== null) this.deps.clearTimeout(this.timer);
    this.timer = null;
  }

  private report(): void {
    const on = this.sources.size > 0 || this.buffer.length > 0 || this.timer !== null;
    if (on !== this.wasActive) {
      this.wasActive = on;
      this.deps.active?.(on);
    }
  }

  /** A source opened or closed a piece. */
  changed(): void {
    const now = this.deps.now();
    if (this.anyOpen()) {
      if (this.timer === null) this.arm(Math.max(now, this.lastSend) + TICK_MS);
    } else if (this.anyPending()) {
      this.arm(now + SETTLE_MS);
    } else {
      this.disarm();
    }
    this.report();
  }

  private collect(now: number): R[] {
    const out = this.buffer;
    this.buffer = [];
    for (const s of this.sources) out.push(...s.take(now));
    return out;
  }

  private fire(): void {
    this.timer = null;
    const now = this.deps.now();
    const open = this.anyOpen();
    // Played again within the 5 s: back to one call a minute.
    if (open && now - this.lastSend < TICK_MS) {
      this.arm(this.lastSend + TICK_MS);
      this.report();
      return;
    }
    this.ship(this.collect(now), false);
    if (open) this.arm(now + TICK_MS);
    this.report();
  }

  private ship(batch: R[], last: boolean): void {
    if (!batch.length && !last) return;
    if (batch.length) this.lastSend = this.deps.now();
    const sent = this.deps.send(batch, last);
    if (sent instanceof Promise) {
      sent.then(
        () => void (this.retries = 0),
        () => this.failed(batch),
      );
    }
  }

  /** Not saved: back in front for the next send, twice at most, within the buffer's cap. */
  private failed(batch: R[]): void {
    if (!batch.length || this.retries >= MAX_RETRIES) {
      this.retries = 0;
      return;
    }
    this.retries++;
    this.buffer.unshift(...batch);
    if (this.buffer.length > MAX_BUFFER) this.buffer.splice(0, this.buffer.length - MAX_BUFFER);
    this.changed();
  }

  /** Everything now. `last`: the window goes (sent even when empty, and players that stop
   *  from now on send at once). `minGapMs`: skipped if a send went out more recently. */
  flushNow(opts: { last?: boolean; minGapMs?: number } = {}): void {
    const now = this.deps.now();
    if (opts.minGapMs && now - this.lastSend < opts.minGapMs) return;
    if (opts.last) this.closing = true;
    this.ship(this.collect(now), !!opts.last);
    this.changed();
  }

  /** Stats off: nothing more goes out. */
  clear(): void {
    this.buffer = [];
    this.disarm();
    this.report();
  }
}
