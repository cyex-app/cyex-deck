// L159 What a stalled live player tries next (d-4 found the stall, stall.ts). Before, every try
// reopened the stream, every 10 s for as long as it stuck: a player that couldn't decode what
// Twitch sent (0.1.14 report, Linux Mint .deb: "Stream stalled. Trying again…" over and over)
// never said why or stopped. Now: a jump to live first (it flushes the pipeline, cheap), then
// reopens; once GIVE_UP_TRIES tries are spent while the playlist went on well past the stuck
// picture (the stream plays, this player can't), it stops and says so, with Try again. A stream
// that stopped on Twitch's side (its playlist stands still) keeps being retried quietly.

export type Rung = 'seek' | 'reopen' | 'giveup';

/** Tries (the jump plus reopens) before it may give up: about 40 s with STALL_MS between. */
export const GIVE_UP_TRIES = 4;
/** How far (ms) the playlist's newest content must be past the picture that stuck: the stream
 *  goes on without this player. Live latency alone keeps it a few seconds ahead. */
export const GREW_MS = 15_000;

/** The next step after `tries` tries. `ahead`: the playlist's newest content minus the newest
 *  shown when it stalled (ms), null when unknown (then it never gives up). */
export function rung(tries: number, ahead: number | null): Rung {
  if (tries === 0) return 'seek';
  if (tries >= GIVE_UP_TRIES && ahead !== null && ahead > GREW_MS) return 'giveup';
  return 'reopen';
}

/** V118-112 Linux: the picture stands still though the next seconds are loaded. It isn't the network,
 *  the player hangs (WebKitGTK now and then, on the hole a lost segment leaves; Mint tester,
 *  2026/12/26: 23 s twice with 8 to 17 s loaded). The 10 s wait is for loading; here a new hls.js
 *  instance on the same session takes over after this. */
export const STUCK_MS = 4000;
/** V118-112 Loaded past the play head (s) for it to count: more than a stream catching up has. */
export const STUCK_AHEAD_S = 2.5;
/** V118-112 Once per this: if it doesn't help, the steps above go on as before. */
export const STUCK_AGAIN_MS = 15_000;

/** `still`: ms the play head stands; `ahead`: s loaded in one piece from it; `last`: ms since the
 *  last time this ran, null never. */
export function isStuck(still: number, ahead: number, last: number | null): boolean {
  return still >= STUCK_MS && ahead >= STUCK_AHEAD_S && (last === null || last >= STUCK_AGAIN_MS);
}

export interface StallFacts {
  step: Rung | 'cleared' | 'again';
  tries: number;
  readyState: number;
  networkState: number;
  pos: number;
  /** Seconds buffered past the play head. */
  ahead: number;
  /** ms the playlist is past the stuck picture, null unknown. */
  grew: number | null;
  /** The element's error, if any: code and WebKit's/GStreamer's message. */
  error: { code: number; message: string } | null;
  /** The last hls.js error (details: message), '' when none. */
  hls: string;
  level: string;
  dropped: { dropped: number; total: number } | null;
  lowLatency: boolean;
  /** V118-63 What hls.js was doing (`loaderFacts`). */
  loader?: string;
}

/** V118-63 hls.js at a stall: its state, the segment it's on (number, KB that came, ms to the first
 *  byte, age of the request) and the source buffers still busy with an append. A Linux tester's
 *  picture stood 14 s five times while the playlist went on: whether a request hung or an append
 *  never ended wasn't in the log. Reads hls.js's insides: '?' when they changed. No addresses. */
export function loaderFacts(hls: unknown, now: number): string {
  type Frag = { sn?: number | string; cc?: number; stats?: { loaded?: number; loading?: { start?: number; first?: number } } };
  type Insides = { streamController?: { state?: string; fragCurrent?: Frag | null }; bufferController?: { tracks?: Record<string, { buffer?: { updating?: boolean } } | undefined> } };
  try {
    const { streamController: sc, bufferController: bc } = (hls ?? {}) as Insides;
    if (typeof sc?.state !== 'string') return '?';
    const out = [sc.state];
    const f = sc.fragCurrent;
    if (f) {
      const { start = 0, first = 0 } = f.stats?.loading ?? {};
      out.push(`sn=${f.sn} cc=${f.cc} kb=${Math.round((f.stats?.loaded ?? 0) / 1024)}`);
      if (start) out.push(`fb=${first ? Math.round(first - start) : '-'} age=${((now - start) / 1000).toFixed(1)}s`);
    }
    const busy = Object.entries(bc?.tracks ?? {}).filter(([, t]) => t?.buffer?.updating).map(([k]) => k);
    if (busy.length) out.push(`busy=${busy.join('+')}`);
    return out.join(' ');
  } catch {
    return '?';
  }
}

const MEDIA_ERRORS = ['', 'aborted', 'network', 'decode', 'not supported'];

/** One log line (logs/player.log) for a stall step. */
export function stallLine(f: StallFacts): string {
  const err = f.error ? ` error=${MEDIA_ERRORS[f.error.code] ?? f.error.code}${f.error.message ? `:${f.error.message}` : ''}` : '';
  const grew = f.grew === null ? '?' : `${Math.round(f.grew / 1000)}s`;
  const dropped = f.dropped ? ` dropped=${f.dropped.dropped}/${f.dropped.total}` : '';
  return (
    `stall ${f.step} try=${f.tries} ready=${f.readyState} net=${f.networkState} pos=${f.pos.toFixed(1)} buffered=${f.ahead.toFixed(1)}s ` +
    `playlist+${grew} level=${f.level || '?'} ll=${f.lowLatency ? 'on' : 'off'}${dropped}${f.loader ? ` loader=${f.loader}` : ''}${err}${f.hls ? ` hls=${f.hls}` : ''}`
  ).slice(0, 600);
}

/** The reason under "The video stopped." (short, plain). `ahead`: seconds buffered past the play head. */
export function stallReason(error: { code: number; message: string } | null, readyState: number, ahead: number): string {
  if (error?.code === 3 || error?.code === 4) return error.message ? `The decoder failed: ${error.message.slice(0, 120)}` : 'The decoder failed.';
  if (ahead < 0.5 && readyState < 2) return 'No video arrived, though the stream went on.';
  if (readyState < 2) return 'No picture came from the video decoder.';
  return 'The picture stopped while the stream went on.';
}
