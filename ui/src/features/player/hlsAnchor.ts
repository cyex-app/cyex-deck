// V115-T1 hls.js runs its demuxer in one Web Worker that every instance shares. The worker is
// built from a blob of hls.js's own source and ended with the last instance using it, so a
// player that reloads in place (audio only, a reopen after a pause, a network retry, the stall
// watchdog) or the next tab's player built after the old one went made the worker afresh each
// time. An instance that goes is now kept a short while, stopped and detached (nothing loads,
// nothing plays, no listeners), so the next one finds the worker running. At most one is kept.

/** How long the last instance that went is kept. Its playlists only: the buffers go with the media. */
export const ANCHOR_MS = 20_000;

/** What of an hls.js instance this needs. */
export interface Retirable {
  stopLoad(): void;
  detachMedia(): void;
  removeAllListeners(): void;
  destroy(): void;
}

export interface Clock {
  set(fn: () => void, ms: number): unknown;
  clear(timer: unknown): void;
}

const timers: Clock = {
  set: (fn, ms) => setTimeout(fn, ms),
  clear: (t) => clearTimeout(t as ReturnType<typeof setTimeout>),
};

export class Anchor {
  #kept: { hls: Retirable; timer: unknown } | null = null;
  private readonly clock: Clock;
  private readonly ms: number;

  constructor(clock: Clock = timers, ms = ANCHOR_MS) {
    this.clock = clock;
    this.ms = ms;
  }

  /** The instance goes for good (rd-2): stopped and detached now, destroyed once a newer one
   *  goes or `ms` passed. What `destroy` does first, in the same order, minus the worker's end. */
  retire(hls: Retirable): void {
    try {
      hls.stopLoad();
      hls.detachMedia();
      hls.removeAllListeners();
    } catch {
      end(hls);
      return;
    }
    const last = this.#kept;
    // The new one holds the worker before the old one lets go of it.
    this.#kept = { hls, timer: this.clock.set(() => this.release(hls), this.ms) };
    if (last) {
      this.clock.clear(last.timer);
      end(last.hls);
    }
  }

  /** Destroys the kept instance (only `hls`, when given). */
  release(hls?: Retirable): void {
    const k = this.#kept;
    if (!k || (hls && k.hls !== hls)) return;
    this.#kept = null;
    this.clock.clear(k.timer);
    end(k.hls);
  }

  get kept(): Retirable | null {
    return this.#kept?.hls ?? null;
  }
}

function end(hls: Retirable): void {
  try {
    hls.destroy();
  } catch {
    // Already half gone: nothing more to free here.
  }
}

/** One per window: hls.js's worker store is per page. */
export const hlsAnchor = new Anchor();
