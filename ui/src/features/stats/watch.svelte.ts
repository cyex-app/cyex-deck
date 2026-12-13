// V115-ST3 Measuring in the page. Each stream player (live, VOD, clip) calls trackPlayer once
// while it sets up. Nothing is listened to while stats are off, the kind isn't counted or the
// channel is excluded; then the video element's own events drive a Counter, and the window's
// one Queue sends what was counted to Rust at most once a minute. Nothing here writes state a
// player reads, and nothing runs per frame or per second. A window that closes (or the app
// quitting) is held by Rust for a moment while it sends what it has (`stats:flush`); pagehide,
// beforeunload and a hidden window send too. What can still be lost: a crash's last minute.

import { untrack } from 'svelte';

import { statsIpc, type StatsSettings, type WatchKind, type WatchReport } from '../../ipc/stats';
import { Counter, gateFor, rateCuts } from './counter';
import { statsPrefs } from './prefs.svelte';
import { Queue, SETTLE_MS } from './queue';
import { type Ctx, fit, toReport } from './report';
import { measured, seen } from './rules';

export interface TrackInput {
  video: HTMLVideoElement;
  kind: WatchKind;
  channel: { id: string | null; login: string; name: string; avatar?: string | null };
  category: string | null;
  startedAt?: string;
  title?: string;
  vodId?: string | null;
  stalled?: boolean;
  vod?: { kind: string; publishedAt: string; lengthS: number; title: string };
  clip?: { slug: string; title: string; lengthS: number };
  /** Read only on transitions and flushes, never on a timer of its own. */
  position: () => number | null;
}

function ctxOf(i: TrackInput): Ctx {
  return {
    kind: i.kind,
    channel: { id: i.channel.id, login: i.channel.login, name: i.channel.name, avatar: i.channel.avatar ?? null },
    category: i.category || null,
    startedAt: i.startedAt ?? null,
    title: i.title ?? null,
    vodId: i.vodId ?? null,
    vod: i.vod ? { ...i.vod } : null,
    clip: i.clip ? { ...i.clip } : null,
  };
}

/** A new channel, broadcast, VOD or clip: the 10 s gate starts over. */
function opening(c: Ctx): string {
  const who = c.channel.id ?? `@${c.channel.login.toLowerCase()}`;
  const what = c.kind === 'live' ? c.startedAt : c.kind === 'vod' ? c.vodId : c.clip?.slug;
  return `${c.kind}|${who}|${what ?? ''}`;
}

/** What ends the open piece without a new opening: a new category, or the rewind VOD found. */
function split(a: Ctx, b: Ctx): boolean {
  return a.category !== b.category || (a.kind === 'live' && a.vodId !== b.vodId);
}

// The window's queue. Created on first use; idle (no timer, no listener) while nothing plays.
let queue: Queue<WatchReport> | null = null;
let unlistenFlush: Promise<() => void> | null = null;

/** The window goes (closing, the app quitting, a reload): everything now, and an answer. */
function flushLast(): void {
  queue?.flushNow({ last: true });
}

/** Hidden (minimised, covered, in the tray): what it has, at most once per 5 s. */
function flushHidden(): void {
  if (document.visibilityState === 'hidden') queue?.flushNow({ minGapMs: SETTLE_MS });
}

/** Listeners only while the queue has something; Rust learns that this window counts, so a
 *  close waits for its last send. */
function listenWindow(on: boolean): void {
  if (on) {
    addEventListener('pagehide', flushLast);
    addEventListener('beforeunload', flushLast);
    document.addEventListener('visibilitychange', flushHidden);
    unlistenFlush ??= statsIpc.onFlush(flushLast);
  } else {
    removeEventListener('pagehide', flushLast);
    removeEventListener('beforeunload', flushLast);
    document.removeEventListener('visibilitychange', flushHidden);
    const u = unlistenFlush;
    unlistenFlush = null;
    void u?.then((f) => f());
  }
  void statsIpc.watch([], on).catch(() => {});
}

/** In calls Rust takes whole; the last one answers a close. Rejects if any wasn't saved. */
function sendAll(batch: WatchReport[], last: boolean): Promise<unknown> | void {
  // Turned off since: nothing more goes out (Rust drops it too); a close still gets its answer.
  const calls = statsPrefs().enabled ? fit(batch) : [];
  if (!calls.length) return last ? statsIpc.watch([], false).catch(() => {}) : undefined;
  return Promise.all(calls.map((c, i) => statsIpc.watch(c, last && i === calls.length - 1 ? false : null)));
}

function windowQueue(): Queue<WatchReport> {
  queue ??= new Queue<WatchReport>({
    now: () => Date.now(),
    setTimeout: (f, ms) => setTimeout(f, ms),
    clearTimeout: (h) => clearTimeout(h as ReturnType<typeof setTimeout>),
    send: sendAll,
    active: listenWindow,
  });
  return queue;
}

const EVENTS = [
  'playing',
  'pause',
  'ended',
  'waiting',
  'seeking',
  'seeked',
  'emptied',
  'loadstart',
  'volumechange',
  'ratechange',
  'enterpictureinpicture',
  'leavepictureinpicture',
] as const;

class Tracker {
  readonly video: HTMLVideoElement;
  private input: TrackInput;
  private ctx: Ctx;
  private counter: Counter<Ctx>;
  private sized = true;
  private rate: number;
  private sizes: ResizeObserver | null = null;
  private off: () => void;
  private q: Queue<WatchReport>;

  constructor(input: TrackInput, heard: boolean) {
    this.video = input.video;
    this.input = input;
    this.ctx = ctxOf(input);
    this.counter = new Counter(this.ctx, gateFor(input.kind, input.clip?.lengthS));
    this.rate = input.video.playbackRate || 1;
    this.counter.nudge(this.rate);
    for (const e of EVENTS) this.video.addEventListener(e, this.onEvent);
    document.addEventListener('visibilitychange', this.onSight);
    if (typeof ResizeObserver !== 'undefined') {
      this.sizes = new ResizeObserver(([entry]) => {
        const r = entry?.contentRect;
        const sized = !!r && r.width > 0 && r.height > 0;
        if (sized === this.sized) return;
        this.sized = sized;
        this.onSight();
      });
      this.sizes.observe(this.video);
    }
    this.q = windowQueue();
    this.counter.set(Date.now(), this.pos(), { ...this.state(), heard });
    this.off = this.q.register(this);
  }

  // Source for the queue.
  get counting(): boolean {
    return this.counter.counting;
  }
  get pending(): boolean {
    return this.counter.pending;
  }
  take(now: number): WatchReport[] {
    return this.counter.flush(now, this.pos()).map(toReport);
  }

  private pos(): number | null {
    const p = this.input.position();
    return typeof p === 'number' && Number.isFinite(p) ? p : null;
  }

  private playing(): boolean {
    const v = this.video;
    return !v.paused && !v.ended && !v.seeking && v.readyState >= 3 && !this.input.stalled;
  }

  private state() {
    const v = this.video;
    const pip = typeof document !== 'undefined' && document.pictureInPictureElement === v;
    return {
      playing: this.playing(),
      visible: seen(document.hidden, this.sized, pip),
      audible: !v.muted && v.volume > 0,
    };
  }

  private onSight = (): void => {
    this.counter.set(Date.now(), this.pos(), this.state());
    this.q.changed();
  };

  private onEvent = (e: Event): void => {
    const now = Date.now();
    const v = this.video;
    switch (e.type) {
      case 'waiting':
        this.counter.wait(now, this.pos());
        break;
      case 'playing':
        this.counter.resume(now, this.pos());
        this.counter.set(now, this.pos(), this.state());
        break;
      case 'seeking':
        // The element already reads the target: the old piece ends at its estimate.
        this.counter.set(now, null, { playing: false });
        break;
      case 'emptied':
      case 'loadstart':
        this.counter.cut(now, null, null);
        this.counter.set(now, null, { playing: false });
        break;
      case 'ratechange': {
        // Live steering (every few seconds with low latency) and small nudges keep the piece.
        const rate = v.playbackRate || 1;
        if (rateCuts(this.ctx.kind, this.rate, rate)) this.counter.cut(now, null, this.pos(), { rate });
        else this.counter.nudge(rate);
        this.rate = rate;
        break;
      }
      default:
        this.counter.set(now, this.pos(), this.state());
    }
    this.q.changed();
  };

  /** The player's data changed (a raid, a category, the rewind VOD found, a stall). */
  update(input: TrackInput, heard: boolean): void {
    const now = Date.now();
    this.input = input;
    const next = ctxOf(input);
    if (opening(next) !== opening(this.ctx)) {
      this.counter.cut(now, null, this.pos(), { ctx: next, opening: true, gateMs: gateFor(next.kind, next.clip?.lengthS) });
    } else if (split(this.ctx, next)) {
      this.counter.cut(now, null, this.pos(), { ctx: next });
    } else {
      this.counter.retag(next);
    }
    this.ctx = next;
    this.counter.set(now, this.pos(), { ...this.state(), heard });
    this.q.changed();
  }

  private detach(): void {
    for (const e of EVENTS) this.video.removeEventListener(e, this.onEvent);
    document.removeEventListener('visibilitychange', this.onSight);
    this.sizes?.disconnect();
    this.sizes = null;
  }

  /** The player went away or has nothing to play: what was counted still goes out. */
  stop(): void {
    this.detach();
    this.counter.stop(Date.now(), this.pos());
    this.off();
  }

  /** Stats off, the kind off or the channel excluded: the open piece is dropped. */
  drop(): void {
    this.detach();
    this.counter.drop();
    this.off();
  }
}

/** Measures one stream player while stats are on. `get` returns null while there is nothing to
 *  count (no video element yet, offline); it's read in an effect, so a change of channel,
 *  category or stream reaches the counter. */
export function trackPlayer(get: () => TrackInput | null): void {
  let t: Tracker | null = null;

  $effect(() => {
    const p: StatsSettings = statsPrefs();
    if (!p.enabled || !p.watchTime) {
      untrack(() => end(true));
      return;
    }
    const input = get();
    const heard = p.countHeard;
    const ok = !!input && measured(p, input.kind, input.channel);
    untrack(() => {
      if (!input) return end(false);
      if (!ok) return end(true);
      if (t && t.video !== input.video) end(false);
      if (t) t.update(input, heard);
      else t = new Tracker(input, heard);
    });
  });

  $effect(() => () => end(false));

  function end(dropIt: boolean): void {
    if (!t) return;
    if (dropIt) t.drop();
    else t.stop();
    t = null;
  }
}
