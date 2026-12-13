// V115-ST3 One player's watch counter: a small state machine fed by the video element's own
// events. No timer of its own: the window's queue asks for what it has (flush) once a minute
// while a piece is open. Times are wall ms (Date.now()); media is seconds into the broadcast,
// VOD or clip, or null when the caller can't tell (then it's estimated from the wall time).

export const GATE_MS = 10_000;
export const CLIP_GATE_MS = 3_000;
export const GRACE_MS = 3_000;
/** Slack on top of the media time when clamping a piece (sleep, late timers). */
export const SLACK_MS = 2_000;
/** Shorter pieces are noise (a play straight into a pause). */
export const MIN_PIECE_MS = 250;
/** Speeds in this band are steering (low latency nudges live between 0.95 and 1.05), not a
 *  choice: they don't end a piece. */
export const STEER_MIN = 0.9;
export const STEER_MAX = 1.1;

/** V115-ST3 A speed change ends the piece only when the user picked a new speed on a VOD or
 *  clip. Live is steered every few seconds and counts real time either way, so it never does. */
export function rateCuts(kind: 'live' | 'vod' | 'clip', before: number, after: number): boolean {
  if (kind === 'live' || before === after) return false;
  const steer = (r: number) => r >= STEER_MIN && r <= STEER_MAX;
  return !(steer(before) && steer(after));
}

export interface Piece<C> {
  startMs: number;
  endMs: number;
  from: number | null;
  to: number | null;
  ctx: C;
  /** The first piece let through in this opening (a clip's counted play). */
  play: boolean;
}

export interface Inputs {
  /** The element plays: not paused, not ended, not seeking, not stalled. */
  playing: boolean;
  /** Seen on screen: window shown and the player not 0 px, or picture in picture. */
  visible: boolean;
  /** Not muted and the volume above 0. */
  audible: boolean;
  /** "Streams you only hear" is on. */
  heard: boolean;
}

/** The gate for an opening: 10 s, clips 3 s or the whole clip if shorter. */
export function gateFor(kind: 'live' | 'vod' | 'clip', clipLengthS?: number): number {
  if (kind !== 'clip') return GATE_MS;
  const whole = clipLengthS && clipLengthS > 0 ? clipLengthS * 1000 * 0.9 : CLIP_GATE_MS;
  return Math.min(CLIP_GATE_MS, whole);
}

/** The length a piece may have: the wall time, at most the media time it moved (at its
 *  speed) plus 2 s, so a sleeping PC or a jumped clock adds nothing. */
export function clampEnd(startMs: number, endMs: number, from: number | null, to: number | null, rate: number): number {
  if (!(endMs > startMs)) return startMs;
  if (from === null || to === null || to < from || !(rate > 0)) return endMs;
  return Math.min(endMs, startMs + ((to - from) / rate) * 1000 + SLACK_MS);
}

export class Counter<C> {
  private inputs: Inputs = { playing: false, visible: true, audible: false, heard: true };
  private rate = 1;
  /** The slowest speed the open piece played at (steering): its clamp allows for it. */
  private slowest = 1;
  /** When a wait (buffering) began, and where. */
  private waitAt: number | null = null;
  private waitMedia: number | null = null;
  private open: { startMs: number; from: number | null } | null = null;
  /** Counted ms in this opening, held pieces included. */
  private counted = 0;
  private held: Piece<C>[] = [];
  private ready: Piece<C>[] = [];
  private played = false;
  private ctx: C;
  private gateMs: number;

  constructor(ctx: C, gateMs: number = GATE_MS) {
    this.ctx = ctx;
    this.gateMs = gateMs;
  }

  /** A piece is open now. */
  get counting(): boolean {
    return this.open !== null;
  }

  /** Pieces are waiting to be sent. */
  get pending(): boolean {
    return this.ready.length > 0;
  }

  private eligible(): boolean {
    const i = this.inputs;
    return i.playing && (i.visible || (i.audible && i.heard));
  }

  private estimate(now: number): number | null {
    const o = this.open;
    return o && o.from !== null ? o.from + ((now - o.startMs) / 1000) * this.rate : null;
  }

  /** A wait that passed the grace ends the piece where the wait began. */
  private settle(now: number): void {
    if (this.open && this.waitAt !== null && now - this.waitAt >= GRACE_MS) {
      this.close(this.waitAt, this.waitMedia);
    }
  }

  private close(endMs: number, media: number | null): void {
    const o = this.open;
    if (!o) return;
    const to = media ?? this.estimate(endMs);
    this.open = null;
    const end = clampEnd(o.startMs, endMs, o.from, to, Math.min(this.rate, this.slowest));
    const len = end - o.startMs;
    if (len < MIN_PIECE_MS) return;
    const piece: Piece<C> = { startMs: o.startMs, endMs: end, from: o.from, to: to === null || o.from === null ? null : Math.max(o.from, to), ctx: this.ctx, play: false };
    this.counted += len;
    this.held.push(piece);
    this.release();
  }

  private release(): void {
    if (this.counted < this.gateMs || !this.held.length) return;
    if (!this.played) {
      this.held[0].play = true;
      this.played = true;
    }
    this.ready.push(...this.held);
    this.held = [];
  }

  private start(now: number, media: number | null): void {
    this.open = { startMs: now, from: media };
    this.slowest = this.rate;
  }

  private reconcile(now: number, media: number | null): void {
    const want = this.eligible() && (this.waitAt === null || this.open !== null);
    if (this.open && !want) this.close(now, media);
    else if (!this.open && want) this.start(now, media);
  }

  /** New element state (from its events, the page's visibility, the player's size). */
  set(now: number, media: number | null, change: Partial<Inputs>): void {
    this.settle(now);
    this.inputs = { ...this.inputs, ...change };
    this.reconcile(now, media);
  }

  /** `waiting` (buffering) began. */
  wait(now: number, media: number | null): void {
    if (this.waitAt !== null) return;
    this.waitAt = now;
    this.waitMedia = media ?? this.estimate(now);
  }

  /** It plays again after a wait: under 3 s nothing changes, from 3 s a new piece starts now. */
  resume(now: number, media: number | null): void {
    this.settle(now);
    this.waitAt = this.waitMedia = null;
    this.reconcile(now, media);
  }

  /** Ends the open piece and starts the next at once: a seek, a new source, a new speed, a new
   *  category or stream. `before` is where the old piece ended (null: estimated), `after` where
   *  the next starts. `opening`: a new channel, VOD or clip; the gate starts over and what it
   *  held is dropped (zapping adds nothing). */
  cut(now: number, before: number | null, after: number | null, next?: { ctx?: C; rate?: number; opening?: boolean; gateMs?: number }): void {
    this.settle(now);
    const was = this.open !== null;
    this.close(now, before);
    if (next?.rate !== undefined) this.rate = next.rate;
    if (next?.ctx !== undefined) this.ctx = next.ctx;
    if (next?.opening) {
      this.held = [];
      this.counted = 0;
      this.played = false;
      this.waitAt = this.waitMedia = null;
      if (next.gateMs !== undefined) this.gateMs = next.gateMs;
    }
    if (was || next?.opening) this.reconcile(now, after);
  }

  /** A speed that doesn't end the piece (steering): the clamp allows for the slowest. The
   *  estimate goes on at the new speed from the piece's start, so the caller's position is
   *  what counts where it has one (live always does once it knows the start). */
  nudge(rate: number): void {
    if (!(rate > 0)) return;
    this.rate = rate;
    this.slowest = Math.min(this.slowest, rate);
  }

  /** Newer details that don't end a piece (a stream title): the open piece takes them. */
  retag(ctx: C): void {
    this.ctx = ctx;
  }

  /** What is ready to send; an open piece is split at `now` so it goes out too. */
  flush(now: number, media: number | null): Piece<C>[] {
    this.settle(now);
    if (this.open) {
      const at = media ?? this.estimate(now);
      this.close(now, at);
      // Straight on, even inside a short wait: the wait's grace still applies to this piece.
      if (this.eligible()) this.start(now, at);
    }
    const out = this.ready;
    this.ready = [];
    return out;
  }

  /** Stops: what passed the gate is kept for the last flush, the open piece is closed. */
  stop(now: number, media: number | null): void {
    this.set(now, media, { playing: false });
  }

  /** Stats off or the channel excluded: everything is dropped, nothing more is counted. */
  drop(): void {
    this.open = null;
    this.held = [];
    this.ready = [];
    this.counted = 0;
  }
}
