// V116-40 One line per live stall over STALL_LOG_MS in `logs\player.log`, so short buffering on the
// owner's machine can be read back: what the buffer, steering, the last segments, the playlist and
// the main thread did. Numbers only; Rust puts the channel's login in front (no URLs, no ids).

/** ms a stall must last to be logged. */
export const STALL_LOG_MS = 300;
/** Lines one player writes at most (a broken stream mustn't fill the log). */
export const STALL_LOG_MAX = 200;
/** ms before a stall in which long tasks count. */
export const TASK_WINDOW_MS = 3000;

/** V118-63 ms after hls.js skipped a gap in which a `seeking` is that skip's. */
const SKIP_MS = 500;

export type FragTime = { sn: number; ttfb: number; load: number };
export type Task = { at: number; dur: number };
export type StallStart = {
  /** performance.now() ms */
  at: number;
  /** s buffered at the last reading before it */
  buf: number;
  rate: number;
  /** s of steering margin (steer.ts) */
  margin: number;
  /** The playlist's newest segment when it stopped. */
  endSn: number | null;
};
export type StallEnd = {
  at: number;
  endSn: number | null;
  /** e.g. 720p60 */
  quality: string;
  /** s behind the broadcast, null when unknown */
  live: number | null;
  visible: boolean;
};

const num = (n: number, digits: number) => (Number.isFinite(n) ? n.toFixed(digits) : '?');
/** Keeps only what a level name is made of: digits, p, letters (no paths or ids get in). */
const plain = (s: string) => s.replace(/[^A-Za-z0-9.]/g, '').slice(0, 12) || '?';

/** The log line for one stall. */
export function stallLine(s: StallStart, e: StallEnd, frags: FragTime[], tasks: Task[]): string {
  const ms = Math.round(e.at - s.at);
  const pl = s.endSn === null || e.endSn === null ? '?' : e.endSn > s.endSn ? 'adv' : 'held';
  const near = tasks.filter((t) => t.at + t.dur >= s.at - TASK_WINDOW_MS && t.at <= e.at);
  const lt = `${near.length}/${near.reduce((m, t) => Math.max(m, Math.round(t.dur)), 0)}`;
  const fr = frags.slice(-3).map((f) => `${Math.round(f.sn)}:${Math.round(f.ttfb)}/${Math.round(f.load)}`).join(',') || '-';
  return [
    `ms=${ms}`,
    `buf=${num(s.buf, 2)}`,
    `rate=${num(s.rate, 2)}`,
    `margin=${num(s.margin, 2)}`,
    `q=${plain(e.quality)}`,
    `live=${e.live === null ? '?' : num(e.live, 1)}`,
    `frags=${fr}`,
    `pl=${pl}`,
    `lt=${lt}`,
    `vis=${e.visible ? 'v' : 'h'}`,
  ].join(' ');
}

/** One player's stall log: the segments and long tasks it saw, the stall under way. */
export class StallLog {
  private start: StallStart | null = null;
  private frags: FragTime[] = [];
  private written = 0;
  private skipAt = -Infinity;

  frag(f: FragTime): void {
    this.frags.push(f);
    if (this.frags.length > 3) this.frags.shift();
  }

  /** It stopped (a `waiting` while playing live). A stall already under way keeps its start. */
  begin(s: StallStart): void {
    this.start ??= s;
  }

  /** V118-63 hls.js moved the play head over a gap itself; its `seeking` follows. */
  skipped(now: number): void {
    this.skipAt = now;
  }

  /** V118-63 A `seeking`: no stall to log, unless it's hls.js's skip or the stall watchdog's own
   *  try (`retry`): the picture stood still until then. Never written before: in a tester's
   *  hour about 25 of 32 stops were missing, and every 14 s one. */
  seek(now: number, retry: boolean): void {
    if (!retry && now - this.skipAt > SKIP_MS) this.start = null;
  }

  /** A pause or new load: no stall to log. */
  cancel(): void {
    this.start = null;
  }

  get open(): boolean {
    return this.start !== null;
  }

  /** V118-103 ms since it stopped; 0 when it plays. */
  lasted(now: number): number {
    return this.start ? now - this.start.at : 0;
  }

  /** It plays again: the line to log, or null (short, none under way, or past STALL_LOG_MAX). */
  end(e: StallEnd, tasks: Task[]): string | null {
    const s = this.start;
    this.start = null;
    if (!s || e.at - s.at < STALL_LOG_MS || this.written >= STALL_LOG_MAX) return null;
    this.written += 1;
    return stallLine(s, e, this.frags, tasks);
  }
}

/** Long tasks the page had lately (one observer for the window), oldest first. */
const tasks: Task[] = [];
let observing = false;

export function watchLongTasks(): void {
  if (observing) return;
  observing = true;
  try {
    if (!PerformanceObserver.supportedEntryTypes?.includes('longtask')) return;
    new PerformanceObserver((l) => {
      for (const e of l.getEntries()) tasks.push({ at: e.startTime, dur: e.duration });
      while (tasks.length > 50) tasks.shift();
    }).observe({ type: 'longtask' });
  } catch {
    // No observer: long tasks read 0/0.
  }
}

export const longTasks = (): Task[] => tasks;
