// hls.js behind one small class (1.1). Loaded on first use, the light build: no
// subtitles, DRM or alternate audio. Quality is chosen here, not by hls.js's bandwidth
// guess (see quality.ts). Audio only (P1) loads the session's audio master instead.

import type HlsType from 'hls.js';
import type { ErrorData, HlsConfig } from 'hls.js';

import type { PlayerSession } from '../../ipc/bindings/PlayerSession';
import type { Quality } from '../../ipc/bindings/Quality';
import { keepAudio } from './audioBytes';
import { delayVideo, justStarted } from './avsync';
import { evenVideo, pictureWidth } from './evenWidth';
import { onShown, pageHidden } from '../../lib/awake';
import { step } from '../../lib/steps';
import { platform, steersSpeed } from '../../lib/platform';
import { settings } from '../../lib/settings.svelte';
import { Away, awayMs, outOfSight } from './away';
import { GRAPH_EVENT, graphDelay } from './gain';
import { behindLive, broadcastLatency, dvrConfig, addAhead, type Ahead, LIVE_FIRST_BYTE_MS, Patience, EDGE_SNAPS, EDGE_WINDOW_MS, edgeJump, liveConfig, liveGain, shiftAheads, liveState, maxLatency, needsLiveSeek, PAUSE_STOP_MS, pausedBehind, rangeEnd, syncDistance } from './liveEdge';
import { Reserve } from './reserve';
import { MANIFEST_POLICY } from './recheck';
import { failReason, networkFailure } from './failReason';
import {
  askPause,
  begin,
  brokeWhilePaused,
  canplayCheck,
  failed,
  initial,
  isJumping,
  isPaused,
  isSwapping,
  jumpBegin,
  jumpEnd,
  landed,
  type LiveState,
  ownPaused,
  paused,
  played,
  playedWhilePaused,
  resumeStep,
  takePending,
  timedOut,
  toLiveStep,
  userPause,
} from './liveMachine';
import { type Choice, levelFor, levelName, lowestLevel } from './quality';
import { recoverMedia } from './mediaRecover';
import { Steer } from './steer';
import { tune } from './tuning';
import { longTasks, StallLog, watchLongTasks } from './stallLog';
import { exposeLive, ll7Old, streamFmp4 } from './fmp4Stream';
import { type Bus, freeAppended } from './spent';
import { dateAt, goneDue, isGone, nextAfter, type Piece, posAt, replayStart } from './replayClock';
import { hlsAnchor } from './hlsAnchor';
import { BUFFER_NOTE_MS, stallStart, stallStep } from './stall';
import { VOD_AHEAD_S, VodStall } from './vodStall';
import { isStuck, loaderFacts, rung, stallLine, stallReason, type Rung } from './stallLadder';
import { playerIpc } from '../../ipc/player';
import { type Owed, owePlay, oweToggle } from './soundGate';
import { type GateChange, soundGate } from './soundGate.svelte';
import { handOff, park } from '../../lib/park';
import { playRefusal, shownOf, StallWatch, type WatchCounts } from './stallWatch';
import { isTorn, tornDue, tornStart } from './torn';
import { rec } from '../../lib/debugRecord.svelte';
import { hostKind } from './hostKind';
import { scanGate } from './mediaScan';
import { systemIpc } from '../../ipc/system';

/** V118-17 One question for all players of this page. */
const pluginScan = scanGate(() => systemIpc.mediaReady());

let hlsModule: Promise<typeof HlsType> | null = null;

function loadHls(): Promise<typeof HlsType> {
  hlsModule ??= import('hls.js/light').then((m) => m.default as unknown as typeof HlsType);
  return hlsModule;
}

/** Why playback stopped, from the proxy's answer. */
/** L19 `codecs`: this system's video stack can't play it (Linux without GStreamer plugins). */
/** L159 `stalled`: the picture stuck through every try while the stream went on (stallLadder.ts). */
export type Failure = 'offline' | 'gone' | 'geo' | 'subs' | 'network' | 'media' | 'codecs' | 'stalled';

export interface Level {
  index: number;
  name: string;
  height: number;
}

export interface Stats {
  resolution: string;
  level: string;
  bitrate: number;
  bandwidth: number;
  latency: number | null;
  buffer: number;
  dropped: { dropped: number; total: number } | null;
}

export class Engine {
  levels = $state.raw<Level[]>([]);
  /** Level playing now, -1 before the first. */
  level = $state(-1);
  choice = $state<Choice>('auto');
  playing = $state(false);
  waiting = $state(true);
  failure = $state<Failure | null>(null);
  /** V103-07 Started paused: the levels are read, nothing loads until it plays. */
  holding = $state(false);
  /** V118-105 The next start ends paused, as the player before it was. */
  landPaused = false;
  /** V1061-03 The source is the broadcast's VOD (Stream Rewind), not the live playlist.
   *  V108-N24 Or the replay of what played here (`replay`): rewound all the same. */
  dvr = $state(false);
  /** V108-N24 The source is the replay; `time` then counts seconds since `origin`. */
  replay = $state(false);
  /** V1061-01 Seconds behind the live point on the live source, null when unknown or rewound. */
  behind = $state<number | null>(null);
  atLive = $state(true);
  sync = $state<number | null>(null);
  /** `video.currentTime`, for the bar. */
  time = $state(0);
  /** End of the buffered range that holds `time`. */
  bufferedEnd = $state(0);
  /** A short readout for the player, taken and cleared by LivePlayer. */
  note = $state<string | null>(null);
  /** d-4 Playing live, the picture hasn't moved for 10 s: it reopens every 10 s until it does. */
  stalled = $state(false);
  /** V110-F62 The picture has been frozen for BUFFER_NOTE_MS, not yet stalled: a quiet note. */
  buffering = $state(false);
  /** L159 Why it gave up on a stall (failure `stalled`), for the note under it. */
  stallReason = $state('');
  /** d-4 Set by LivePlayer: an ad break waits on purpose, that's no stall. */
  adBreak = false;
  /** V118-75 Set by LivePlayer: the PC's sound output hangs, no reopen helps. */
  outputHangs = false;
  /** Live players: reopens the stream, live when `at` is null, else the VOD from there. */
  onreopen: ((at: number | null) => void) | null = null;
  /** V108-N24 A replay segment Twitch no longer has. */
  ongone: ((uri: string) => void) | null = null;
  /** V116-40 A live stall over 300 ms: its line for `logs\player.log` (session id, line). */
  onstall: ((id: string, line: string) => void) | null = null;

  private hls: HlsType | null = null;
  private H: typeof HlsType | null = null;

  /** V109-F73 The live frame on screen's program date time (ms); null off live or unknown. */
  get playingDate(): number | null {
    return this.liveSrc ? (this.hls?.playingDate?.getTime() ?? null) : null;
  }
  /** V1061-01 U11 Pause, jump and swap state (liveMachine.ts). */
  private st = $state.raw<LiveState>(initial());
  private stopTimer: ReturnType<typeof setTimeout> | undefined;
  /** d-1 Behind live at the user's pause, null when unknown or not live; ticks once a second while paused. */
  private behindAtPause: number | null = null;
  private pauseTick: ReturnType<typeof setInterval> | undefined;
  /** V108-LL2 */
  private readonly steer = new Steer();
  /** V118-103 How much further back this stream plays: its long pieces and long stops. */
  private readonly reserve = new Reserve();
  /** V116-40 Stalls for `logs\player.log`; what it read before one. */
  private readonly stallLog = new StallLog();
  private lastAhead = Number.NaN;
  /** V118-62 How long a segment may send nothing; kept across loads, the line stays the same. */
  private readonly patience: Patience;
  private endSn: number | null = null;
  /** V116-40 This load has played: a `waiting` from now on is a stall, not the start. */
  private played = false;
  /** V111-32 s a Live press would gain now (the button works at "Live" from DRIFT_GAIN). */
  gain = $state(0);
  /** V111-32 After a Live press (low latency): until when, and how many more moves, it may go
   *  forward inside the buffer. */
  private edgeUntil = 0;
  private edgeLeft = 0;
  /** V111-32 Buffer readings while playing live (low latency); emptied by a jump out of the buffer. */
  private aheads: Ahead[] = [];
  /** V111-32 Play head and clock at the last reading: a seek of anyone else's empties the readings. */
  private aheadPos = { t: 0, at: 0 };
  /** d-4 Counts from when the player was made, not from when the app started: a player that
   *  hadn't moved by its first check (a tab opened while others load) read as stalled at once. */
  private stall = stallStart(performance.now());
  private stallTimer: ReturnType<typeof setInterval> | undefined;
  /** L159 Tries since the stall began (stallLadder.ts). */
  private stallTries = 0;
  /** L159 The last hls.js error, for the stall log. */
  private lastErr = '';
  /** V116-17 What the clock and the picture did between checks, from the media events. */
  private readonly watch = new StallWatch();
  /** V119-07 */
  private readonly vodStall = new VodStall();
  /** V116-17 (c, e) This load (or media recovery) has media in: the stall clock may run. */
  private loaded = false;
  /** V116-17 Frames shown (decoded minus dropped) at the last check, null when not counted. */
  private framesAt: number | null = null;
  /** V116-17 Out of sight (sight()): no frame counting. */
  private out = false;
  /** V116-17 (d) Diagnostics, read over CDP as `video.cyexStall`; never shown. */
  private readonly diag: { counts: WatchCounts; refusals: Record<string, number>; lastRefusal: { name: string; at: number } | null } = {
    counts: this.watch.counts,
    refusals: {},
    lastRefusal: null,
  };
  private lastUpdate = 0;
  /** V118-112 When a hanging player last got a new instance (`isStuck`), null never. */
  private stuckAt: number | null = null;
  /** qd-2 Discontinuity (cc) of the fragment playing, null before one plays. */
  private playCc: number | null = null;
  /** qd-3 The live playlist's newest content (program date time, ms). */
  private edgeDate: number | null = null;
  /** h3 Live fragments loading: where the playlist puts them (sn → s). */
  private planned = new Map<number, number>();
  /** h3 The first fragment hls.js placed off its spot, and that spot; null when none. */
  private tornSn: number | null = null;
  private tornAt: number | null = null;
  private session: PlayerSession | null = null;
  /** VODs: where to begin, in seconds. */
  private startAt = -1;
  /** V108-N24 The replay's clock start (ms), the stream's start. */
  private origin = 0;
  /** V108-N24 A missing segment is being skipped. */
  private skipping = false;
  /** V108-N24 A missing segment ahead of the play head: where it starts (playlist seconds)
   *  and where play goes on after it. Skipped when the play head gets there. */
  private goneAhead: { start: number; next: number | null } | null = null;
  private playerPx = 720;
  // V110-F83 When the last media-error recoveries ran (see mediaRecover.ts).
  private recovered: number[] = [];
  /** rd-2 Counts loads: only the newest makes an hls instance. */
  private loads = 0;
  /** V103-03 */
  private readonly away = new Away(
    () => this.drop(),
    () => awayMs(settings.v.player.awaySecs),
  );
  /** V108-N22 Out of sight in "audio only" mode: the audio track plays until it shows again. */
  private audioAway = false;
  /** The page hides the player: its tab plays in the background (V102-15). */
  private hidden = false;
  /** V107-H1 The window is minimized, in the tray or covered. */
  private pageHidden = pageHidden();
  private readonly off: () => void;
  /** K3 Stops listening for boost graph changes of the current hls. */
  private unGraph: () => void = () => {};
  private graphTimer: ReturnType<typeof setTimeout> | undefined;
  /** L1 Destroyed: nothing starts or loads on it again. */
  private gone = false;
  /** v1.07 A load error since the last loaded segment. */
  private erred = false;
  /** L148 What was asked while the sound server didn't answer, done once it's back. */
  private owed: Owed = {};
  /** L148 hls instances to destroy once the server answers (destroying one tears the player down). */
  private doomed: HlsType[] = [];
  private readonly offBack: () => void;
  private readonly offPlayer: () => void;
  /** L147 hls.js may pull the play head to the edge (off while it doesn't move on Linux). */
  private pulling = true;
  /** V116-42 When the current load began (ms), until its first frame; for the debug report. */
  private loadAt: number | null = null;
  private wasMuted: boolean | null = null;

  constructor(
    private readonly video: HTMLVideoElement,
    private readonly live: boolean,
    private readonly lowLatency: boolean,
  ) {
    this.patience = new Patience(lowLatency ? LIVE_FIRST_BYTE_MS.low : LIVE_FIRST_BYTE_MS.normal);
    const on = (name: string, f: () => void) => video.addEventListener(name, f);
    const set = {
      play: () => {
        // Any own pause event came first or was dropped.
        this.st = played(this.st);
        this.unhold();
        this.onPlay();
      },
      playing: () => {
        this.endStall();
        // V116-42 Start to first frame.
        if (this.loadAt !== null) {
          step('playing', performance.now() - this.loadAt);
          rec('first-frame', { ms: Math.round(performance.now() - this.loadAt), live: this.liveSrc, path: this.hls ? 'hls.js (MSE)' : 'native' });
          this.loadAt = null;
        }
        this.played = true;
        this.playing = true;
        this.leftPaused = false;
        this.waiting = false;
        this.loaded = true;
        this.st = landed(this.st);
      },
      pause: () => {
        this.onPause();
        // V118-63 The stall watchdog's own pause (its jump to live) goes on counting.
        if (!this.stalled || isPaused(this.st)) this.stallLog.cancel();
      },
      waiting: () => {
        // V108-LL6 Ran dry while steering (not a seek): keep more spare on this stream.
        if (this.steer.steering && !video.seeking) this.steer.dry(performance.now() / 1000);
        this.beginStall();
        this.waiting = true;
        this.checkTorn();
        this.checkGone();
      },
      canplay: () => this.onCanplay(),
      timeupdate: () => {
        this.watch.time(video.currentTime, performance.now(), video.seeking, video.playbackRate);
        this.tick();
      },
      // V116-17 Seeks (ours, hls.js's nudges and hole skips) are no play.
      seeking: () => {
        this.stallLog.seek(performance.now(), this.stalled);
        this.watch.seeking();
      },
      seeked: () => {
        this.watch.seeked(video.currentTime, performance.now());
        this.tick();
      },
      // Q21 a The rewind VOD ran out after the stream ended.
      ended: () => this.dvr && this.fail('offline'),
      // V116-42 The element's own errors, and sound switched on or off.
      error: () => rec('media-error', { code: video.error?.code ?? 0, message: (video.error?.message ?? '').slice(0, 120) }),
      volumechange: () => {
        if (this.wasMuted !== null && this.wasMuted !== video.muted) rec('sound', { muted: video.muted });
        this.wasMuted = video.muted;
      },
      enterpictureinpicture: () => this.sight(),
      leavepictureinpicture: () => this.sight(),
    };
    for (const [name, f] of Object.entries(set)) on(name, f);
    this.stallTimer = setInterval(() => {
      if (live) this.checkStall();
      this.checkVod();
    }, 1000);
    (video as unknown as { cyexStall?: unknown }).cyexStall = this.diag;
    const unShown = onShown((h) => {
      this.pageHidden = h;
      this.sight();
    });
    this.offPlayer = soundGate.add();
    // L165 No pipeline yet: nothing of it waits on the sound server.
    if (video.networkState === HTMLMediaElement.NETWORK_EMPTY) soundGate.empty(video);
    this.offBack = soundGate.onChange((c) => void this.changed(c));
    this.off = () => {
      for (const [name, f] of Object.entries(set)) video.removeEventListener(name, f);
      unShown();
    };
  }

  /** `hold`: paused until played (V103-07). `dvr`: the session is the rewind VOD (V1061-03).
   *  `replay`: it's the replay (V108-N24), `startAt` in its playlist; `at` is where that is in
   *  seconds since `origin` (ms). */
  async start(
    session: PlayerSession,
    choice: Choice,
    startAt = -1,
    hold = false,
    dvr = false,
    replay: { origin: number; at: number } | null = null,
  ): Promise<void> {
    // Q14 a A swap: silent, nothing plays meanwhile.
    if (this.gone) return;
    const swap = !!this.hls;
    this.st = begin(this.st, swap, dvr);
    this.started = true;
    this.vodStall.reset();
    if (this.landPaused) {
      this.st = { ...this.st, pendingPause: true };
      this.leftPaused = true;
    }
    this.landPaused = false;
    if (swap) this.quietPause();
    this.dvr = dvr || !!replay;
    this.replay = !!replay;
    if (replay) this.audioAway = false;
    this.origin = replay?.origin ?? 0;
    this.skipping = false;
    this.goneAhead = null;
    clearTimeout(this.stopTimer);
    this.unhold();
    if (replay) this.time = replay.at;
    else if (dvr) this.time = startAt;
    this.behind = null;
    this.gain = 0;
    this.edgeLeft = 0;
    this.aheads = [];
    this.sync = null;
    this.atLive = !dvr;
    this.session = session;
    this.choice = choice;
    this.startAt = startAt;
    this.holding = hold;
    // d-4 A new source gets its full 10 s to start moving; a reopen after a stall keeps counting.
    if (!this.stalled) {
      this.stall = stallStart(performance.now(), this.video.currentTime);
      this.stallTries = 0;
    }
    await this.load();
  }

  get paused(): boolean {
    return this.video.paused;
  }

  /** V118-105 The user paused it and it hasn't played since. Not read from the video or the state:
   *  the reload when the sound comes back leaves both looking like a start on its way. */
  leftPaused = false;
  /** V118-105 `start` ran: `choice` and `leftPaused` say something. */
  started = false;

  /** V1061-03 Q14 a One source swaps for the other: no spinner unless it takes long. */
  get swapping(): boolean {
    return isSwapping(this.st);
  }

  /** A deliberate pause, e.g. a clip over the rewound stream (Q22 b). */
  pause(): void {
    if (this.held) return void (this.owed = owePlay(this.owed, false));
    this.st = askPause(this.st);
    this.video.pause();
  }

  /** The user's pause (the player's button, a key). L148 Owed while the sound server doesn't answer. */
  userPause(): void {
    if (this.held) return void (this.owed = oweToggle(this.owed, this.video.paused));
    this.video.pause();
  }

  /** L148 The sound server doesn't answer: the note shows. L165 The player holds its calls only
   *  while its sound sink is on that server (`held`); otherwise it plays without sound. */
  get soundHeld(): boolean {
    return soundGate.blocked && !!this.session;
  }

  /** L148 L165 Calls into this video's sound wait now. */
  private get held(): boolean {
    return soundGate.holds(this.video);
  }

  /** V1061-01 Play: a live player decides where it goes on (LivePlayer's play paths). */
  async resume(): Promise<void> {
    if (this.held) return void (this.owed = owePlay(this.owed, true));
    const r = resumeStep(this.st, { live: this.live, holding: this.holding, dvr: this.dvr, hasHls: !!this.hls, now: performance.now() });
    this.st = r.s;
    // Played again mid-jump after a pause: the jump plays when it lands.
    if (r.step === 'wait') return;
    if (r.step === 'direct') {
      // V118-105 Play pressed while it was still to land paused.
      this.landPaused = false;
      this.st = { ...this.st, pendingPause: false };
      void this.playNow();
      return;
    }
    clearTimeout(this.stopTimer);
    const plan = r.step;
    const pos = r.pos;
    if (plan === 'stay') {
      this.hls?.resumeBuffering();
      void this.playNow();
    } else if (plan === 'sync') {
      await this.toLive(true);
    } else if (plan === 'reload') {
      if (this.hls) {
        this.hls.startLoad(pos);
        void this.playNow();
      } else this.onreopen?.(pos);
    } else {
      this.onreopen?.(null);
    }
  }

  /** V1061-01/02/05 To the live point of this session, playing when asked. The rewind VOD,
   *  a stopped or missing session reopen the live stream instead. */
  async toLive(play = true): Promise<void> {
    if (this.held) return void (this.owed = { ...this.owed, live: true, play });
    const r = toLiveStep(this.st);
    if (!r) return;
    clearTimeout(this.stopTimer);
    this.st = r.s;
    const hls = this.hls;
    if (this.dvr || !hls || r.stopped) {
      this.onreopen?.(null);
      return;
    }
    // qd-2 Waiting for hls.js's next reload (up to a target duration, 6 s on Twitch) made Play
    // slow. Only a playlist that stopped coming is waited for.
    const age = performance.now() - this.lastUpdate;
    if (age > STALE_PLAYLIST_MS && !(await this.levelUpdate(hls, 4000))) {
      if (this.hls === hls) this.onreopen?.(null);
      return;
    }
    // qd-2 A few seconds old, hls.js keeps the sync point inside the old playlist: it lands up to
    // 5 s short of live and the button reads -0:05 at the next reload. Asked for now, one round trip.
    if (age > FRESH_PLAYLIST_MS && reloadNow(hls)) await this.levelUpdate(hls, 1000);
    if (this.hls !== hls) return;
    const t = hls.liveSyncPosition;
    if (t === null) return void this.onreopen?.(null);
    const v = this.video;
    if (play) this.armEdge();
    if (!needsLiveSeek(t, v.currentTime)) {
      hls.resumeBuffering();
      if (play) void this.playNow(v);
      return;
    }
    // qd-2 Seek first, then buffer: resumed at the old spot, hls.js first fetched the segments
    // after the paused buffer, and the live ones waited behind them.
    if (rangeEnd(v.buffered, t) !== null) {
      this.moveIn(t - v.currentTime);
      v.currentTime = t;
      hls.resumeBuffering();
      if (play) void this.playNow(v);
      return;
    }
    // qd-2 Live is past a discontinuity the buffer isn't in (an ad switch, a restart): hls.js
    // didn't place the new part, the seek waited 4 s and more. A new instance on this session
    // starts there like a fresh open.
    const at = hls.levels[hls.loadLevel]?.details?.fragments.find((f) => t >= f.start && t < f.start + f.duration);
    if (play && at && this.playCc !== null && at.cc !== this.playCc) {
      this.quietPause();
      return void this.load();
    }
    // Q14 a Silent while it loads there: no pop, no repeated seconds.
    this.aheads = [];
    this.st = jumpBegin(this.st);
    this.quietPause();
    v.currentTime = t;
    hls.resumeBuffering();
    const landed = await waitFor(v, 'canplay', tune().canplayMs);
    this.st = jumpEnd(this.st);
    if (this.hls !== hls) return;
    const p = takePending(this.st);
    this.st = p.s;
    if (p.pending) this.markPaused();
    // qd-2 Still nothing there: the same, a new instance (the old wait was 4 s, then stuck).
    else if (!landed && play) void this.load();
    else if (play) {
      this.armEdge();
      await this.playNow(v);
    }
  }

  /** V111-32 Spare buffer a jump to the edge leaves: the middle of steering's 1× band (V111-38),
   *  so it doesn't speed up or slow down right after, plus steering's extra (the margin a stream
   *  earns, V108-LL6/V111-38, out of sight V108-P10), so a press never undoes what steering keeps. */
  private spare(): number {
    return this.steer.keep;
  }

  private armEdge(): void {
    if (!this.lowLatency) return;
    this.edgeUntil = performance.now() + EDGE_WINDOW_MS;
    this.edgeLeft = EDGE_SNAPS;
  }

  /** V111-32 A seek of `d` s inside the buffer: the readings move along. */
  private moveIn(d: number): void {
    this.aheads = d > 0 ? shiftAheads(this.aheads, d) : [];
    this.aheadPos.t += d;
  }

  /** V111-32 From `tick`: reads the buffer while playing live with low latency; after a Live
   *  press, once the readings show more spare than steering keeps, the play head goes there. */
  private edgeStep(end: number | null): number | null {
    const v = this.video;
    if (v.seeking) return null;
    const now = performance.now() / 1000;
    const last = this.aheadPos;
    this.aheadPos = { t: v.currentTime, at: now };
    const seeked = Math.abs(v.currentTime - last.t - (now - last.at) * v.playbackRate) > 0.5;
    if (!this.lowLatency || v.paused || this.waiting || this.adBreak || this.holding || isJumping(this.st) || end === null || seeked) {
      this.aheads = [];
      return null;
    }
    this.aheads = addAhead(this.aheads, now, end - v.currentTime);
    const d = edgeJump(this.aheads, this.spare());
    if (d === null || !this.edgeLeft) return d;
    if (performance.now() > this.edgeUntil) {
      this.edgeLeft = 0;
      return d;
    }
    // L148 No seek while the sound server doesn't answer.
    if (this.held) return null;
    this.edgeLeft--;
    this.moveIn(d);
    v.currentTime += d;
    this.steer.reset();
    return null;
  }

  /** V1061-03 A seek inside the rewind VOD. V108-N24 In the replay `t` counts from the
   *  stream's start: placed by the segments' dates. */
  seekIn(t: number): void {
    if (!this.dvr) return;
    if (this.held) return void (this.owed = { ...this.owed, seek: t });
    if (this.replay) {
      const pos = posAt(this.pieces(), this.origin + t * 1000);
      if (pos === null) return;
      this.video.currentTime = pos;
    } else this.video.currentTime = t;
    this.time = t;
  }

  /** P1 Switching to or from audio only reloads; other choices switch at the next segment. */
  async choose(choice: Choice): Promise<void> {
    const reload = (choice === 'audio') !== (this.choice === 'audio');
    this.choice = choice;
    // V108-N24 The replay has what played, in its qualities: a new one counts from live on.
    // To or from audio only it's the other track, from the same spot.
    if (this.replay) {
      if (reload) this.onreopen?.(this.time);
      return;
    }
    if (!reload) return this.apply(true);
    // A VOD carries on where it was.
    if (!this.liveSrc) this.startAt = this.video.currentTime;
    await this.load();
  }

  /** The player's height on screen, in device pixels: "auto" picks by it. 0 is out of
   *  sight: the quality stays for a minute, then drops until it shows again (V103-03). */
  fit(px: number): void {
    this.hidden = px <= 0;
    const moved = !this.hidden && Math.abs(px - this.playerPx) >= 40;
    if (moved) this.playerPx = px;
    if (!this.sight() && moved && this.choice === 'auto') this.apply(true);
  }

  stats(): Stats {
    const v = this.video;
    const hls = this.hls;
    const lvl = hls?.levels[hls.currentLevel];
    const q = v.getVideoPlaybackQuality?.();
    const buffer = (rangeEnd(v.buffered, v.currentTime) ?? v.currentTime) - v.currentTime;
    return {
      resolution: v.videoWidth ? `${pictureWidth(v)}×${v.videoHeight}` : 'audio',
      level: lvl ? (lvl.height ? levelName(lvl) : 'audio') : '',
      bitrate: lvl?.bitrate ?? 0,
      bandwidth: hls?.bandwidthEstimate ?? 0,
      // V108-LL4 From the playing frame's date, as twitch.tv counts it (not hls.latency).
      latency: this.liveSrc && hls ? broadcastLatency(Date.now(), hls.playingDate?.getTime()) : null,
      buffer,
      dropped: q ? { dropped: q.droppedVideoFrames, total: q.totalVideoFrames } : null,
    };
  }

  destroy(): void {
    this.gone = true;
    step('gone');
    clearTimeout(this.stopTimer);
    clearInterval(this.pauseTick);
    clearInterval(this.stallTimer);
    this.away.stop();
    this.off();
    this.unGraph();
    this.loads += 1;
    this.offPlayer();
    this.offBack();
    // L151 Linux: the teardown waits on the sound server on the main thread, so a tab switch
    // only stops this one loading; it goes once the new tab's player plays (park.ts handOff).
    const handoff = platform.os === 'linux' && !this.held && this.hls !== null;
    if (handoff) {
      this.hls!.stopLoad();
      this.doomed.push(this.hls!);
      this.hls = null;
    } else this.dropHls();
    // L148 Taken out of the page, WebKit pauses the video, and the teardown waits on the
    // server: while it doesn't answer the video waits in the document, torn down once it's back.
    if (this.doomed.length) {
      const doomed = this.doomed.splice(0);
      const release = () => doomed.forEach((h) => h.destroy());
      if (handoff) handOff(this.video, release);
      else park(this.video, release);
    }
  }

  /** rd-2 The old instance goes for good: nothing of it loads on. L148 While the sound server
   *  doesn't answer it only stops loading; it's destroyed once the server is back. V115-T1
   *  Otherwise it's kept a moment, stopped and detached, so hls.js's worker lives on for the next
   *  instance (hlsAnchor.ts). */
  private dropHls(): void {
    const hls = this.hls;
    this.hls = null;
    if (!hls) return;
    if (!this.held) return hlsAnchor.retire(hls);
    hls.stopLoad();
    this.doomed.push(hls);
  }

  /** L148 The sound server answers again: what was held goes. L149 After it had been gone the
   *  player had lost its connection to it (no sound): it gets a new source. L165 So does a
   *  player that started without sound; and on any change, what this video may do now goes
   *  (e.g. "stalled" to "full": a video with no pipeline yet loads, without sound). */
  private async changed(c: GateChange): Promise<void> {
    if (this.gone) return;
    if (c.back) for (const h of this.doomed.splice(0)) h.destroy();
    const o = this.owed;
    const reload = c.back && !!this.hls && (c.lost || soundGate.isQuiet(this.video));
    if ((o.load || reload) && soundGate.holdsLoad(this.video)) return;
    if (this.held) return;
    this.owed = {};
    if ((o.load || reload) && this.session) {
      if (!this.liveSrc) this.startAt = this.video.currentTime;
      await this.load();
    }
    if (o.seek !== undefined) this.seekIn(o.seek);
    if (o.live) return void this.toLive(o.play !== false);
    if (o.play === true && this.video.paused) void this.resume();
    else if (o.play === false && !this.video.paused) this.userPause();
  }

  /** `again`: a media error's reload, which keeps counting against its budget. */
  private async load(again = false): Promise<void> {
    const session = this.session;
    if (!session || this.gone) return;
    // L165 Not on a guess: the first source waits for Rust's first word on the sound server.
    const known = soundGate.known();
    if (known) {
      await known;
      if (this.session !== session || this.gone) return;
    }
    // V118-17 Nor while the plugin scan at start still runs: the page would stand still for its own.
    const scan = platform.os === 'linux' ? pluginScan.wait() : undefined;
    if (scan) {
      this.waiting = true;
      await scan;
      if (this.session !== session || this.gone) return;
    }
    // L148 A new source tears the old player down: not while the sound server doesn't answer.
    if (soundGate.holdsLoad(this.video)) return void (this.owed = { ...this.owed, load: true });
    const n = ++this.loads;
    this.dropHls();
    this.failure = null;
    this.waiting = true;
    if (!again) this.recovered = [];
    this.erred = false;
    this.loaded = false;
    this.playCc = null;
    this.planned.clear();
    this.tornAt = null;
    this.played = false;
    this.loadAt = performance.now();
    step('load', this.audioNow ? 1 : 0, this.liveSrc ? 1 : 0);
    this.endSn = null;
    if (!this.stalled) this.stallLog.cancel();
    const Hls = await loadHls();
    // rd-2 A newer load (or start) came meanwhile: it makes the instance, or two would load.
    if (this.session !== session || n !== this.loads || this.gone) return;
    // L165 The server stopped answering meanwhile.
    if (soundGate.holdsLoad(this.video)) return void (this.owed = { ...this.owed, load: true });
    this.dropHls();
    // L19 No MediaSource (WebKitGTK without GStreamer's plugins): say so, don't spin.
    if (platform.os === 'linux' && typeof Hls.isSupported === 'function' && !Hls.isSupported()) return this.fail('codecs');
    const hls = new Hls(this.config());
    this.hls = hls;
    // V108-N24 Where the replay was asked to start (ms), read before its playlist comes.
    const replayAt = this.origin + this.time * 1000;
    // V108-LL7 With low latency, fMP4 segments stream whole (fmp4Stream.ts).
    if (this.liveSrc && !this.replay) {
      if (this.lowLatency && !ll7Old()) streamFmp4(hls);
      exposeLive(hls);
    }
    // V118-71 GStreamer aborts now and then on a picture 284 or 852 wide.
    if (platform.os === 'linux') evenVideo(this.video, hls, Hls.Events.BUFFER_APPENDING);
    // Captions there read the stream's sound from here.
    if (platform.os === 'linux' && platform.captions) keepAudio(this.video, hls, Hls.Events.BUFFER_APPENDING);
    freeAppended(hls as unknown as Bus, { appending: Hls.Events.BUFFER_APPENDING, appended: Hls.Events.BUFFER_APPENDED });
    this.H = Hls;
    // K3 A boosted video's picture waits for its Web Audio sound. A new delay reloads the
    // buffer at the play head, so it's in sync at once. Read again when the graph changes,
    // until the context has its output latency (a moment after it starts).
    const check = delayVideo(hls, Hls.Events.BUFFER_APPENDING, () => graphDelay(this.video), () => this.resync(hls));
    this.unGraph();
    const onGraph = (tries = 25) => {
      clearTimeout(this.graphTimer);
      if (this.hls !== hls || check() || tries <= 0) return;
      this.graphTimer = setTimeout(() => onGraph(tries - 1), 200);
    };
    const graphed = () => onGraph();
    this.video.addEventListener(GRAPH_EVENT, graphed);
    this.unGraph = () => {
      clearTimeout(this.graphTimer);
      this.video.removeEventListener(GRAPH_EVENT, graphed);
    };
    hls.on(Hls.Events.MANIFEST_PARSED, () => {
      // V107-N7a The audio master has no video levels: the menu keeps the last ones, so a
      // quality can be picked straight from audio only (it offered just Auto before).
      // V108-N24 The replay is one playlist: the menu keeps the stream's levels too.
      if (!this.replay && (!this.audioNow || !this.levels.some((l) => l.height > 0))) {
        this.levels = hls.levels
          .map((l, index) => ({ index, name: l.height ? levelName(l) : 'Audio only', height: l.height }))
          .sort((a, b) => b.height - a.height);
      }
      this.apply(false);
      // V108-N24b The replay's spot is placed in this very playlist (its segments are in by
      // now) before anything loads. Placed again at LEVEL_LOADED, a second startLoad aborted
      // the first segments mid-load and hls.js never loaded again: a spinner for good, Live
      // dead, whenever the ring had trimmed its front since the offset was read.
      if (this.replay) this.startAt = replayStart(hls.levels[0]?.details?.fragments, replayAt, this.startAt);
      if (this.holding) {
        this.waiting = false;
        return;
      }
      // With autoStartLoad off hls.js skips `startPosition`: a VOD would start at 0 (P5, P7).
      hls.startLoad(this.liveSrc ? -1 : this.startAt);
      // Paused during the swap, or reopened while paused (rd-2): it lands paused (Q14 a),
      // this instance's buffering paused too.
      if (this.st.pendingPause || isPaused(this.st)) {
        this.st = takePending(this.st).s;
        this.waiting = false;
        return this.markPaused(this.liveSrc ? undefined : this.startAt);
      }
      void this.playNow();
    });
    hls.on(Hls.Events.LEVEL_SWITCHED, (_, d) => {
      if (!this.replay) this.level = d.level;
      const l = hls.levels[d.level];
      rec('quality', { to: l ? (l.height ? levelName(l) : 'audio') : d.level, auto: hls.autoLevelEnabled });
    });
    // qd-2 The discontinuity the play head is in.
    hls.on(Hls.Events.FRAG_CHANGED, (_, d) => (this.playCc = d.frag.cc));
    hls.on(Hls.Events.LEVEL_UPDATED, (_, d) => {
      this.lastUpdate = performance.now();
      if (this.hls === hls) this.endSn = d.details.endSN;
      // qd-3 The newest content the playlist has (program date time), for the stall check.
      const last = d.details.fragments.at(-1);
      if (this.hls === hls && this.liveSrc && !this.replay) {
        this.reserve.pieces(d.details.fragments.slice(-7).map((f) => f.duration));
        this.aim();
      }
      if (this.liveSrc && last?.programDateTime != null) this.edgeDate = last.programDateTime + last.duration * 1000;
      this.tick();
    });
    hls.on(Hls.Events.ERROR, (_, d) => {
      if (!d.fatal) this.erred = true;
      this.lastErr = `${d.details}${d.error?.message ? `: ${d.error.message}` : ''}`.slice(0, 160);
      // V116-42 Host kind and status only, never the address.
      rec('player-error', { type: d.type, details: d.details, fatal: d.fatal, status: d.response?.code ?? 0, host: hostKind(d.frag?.url ?? d.url ?? '') });
      if (this.hls === hls && d.details === Hls.ErrorDetails.FRAG_LOAD_TIMEOUT) this.patience.timedOut();
      this.watchError(Hls, d);
      this.onError(Hls, d);
    });
    // V116-17 (c) Media is in: from now the stall clock runs (start-up was the loader's).
    hls.on(Hls.Events.FRAG_BUFFERED, () => {
      if (this.hls === hls) this.loaded = true;
    });
    // v1.07 hls.js steps down a quality on a load error and stays there: once a segment
    // loads again, the picked quality comes back (it stayed at 160p after a blip).
    hls.on(Hls.Events.FRAG_LOADED, (_, d) => {
      // V116-40 First byte and whole load (ms) of the last segments, for the stall log.
      const l = d.frag.stats.loading;
      if (this.hls === hls) this.patience.came(l.first - l.start);
      if (this.liveSrc && this.hls === hls && typeof d.frag.sn === 'number') this.stallLog.frag({ sn: d.frag.sn, ttfb: l.first - l.start, load: l.end - l.start });
      if (!this.erred || this.hls !== hls) return;
      this.erred = false;
      this.apply(true);
    });
    // h3 A clock jump hls.js got no discontinuity for (torn.ts).
    hls.on(Hls.Events.FRAG_LOADING, (_, d) => {
      if (!this.liveSrc || typeof d.frag.sn !== 'number') return;
      this.planned.set(d.frag.sn, d.frag.start);
      if (this.planned.size > 40) this.planned.delete(this.planned.keys().next().value!);
    });
    hls.on(Hls.Events.LEVEL_PTS_UPDATED, (_, d) => {
      const sn = d.frag.sn;
      if (!this.liveSrc || typeof sn !== 'number' || this.tornAt !== null || !isTorn(this.planned.get(sn), d.start)) return;
      this.tornSn = sn;
      this.tornAt = this.planned.get(sn)!;
      this.checkTorn();
    });
    // h3 The instance after a torn fragment starts there, not before: the old timeline would tear again.
    const tornSn = this.tornSn;
    if (tornSn !== null) {
      hls.once(Hls.Events.LEVEL_LOADED, (_, d) => {
        if (this.tornSn === tornSn) this.tornSn = null;
        const at = tornStart(d.details.fragments, tornSn, hls.liveSyncPosition);
        if (at !== null && this.hls === hls) hls.startLoad(at);
      });
    }
    hls.loadSource(this.audioNow ? session.audio : session.url);
    // L165 The pipeline is built now: with a sound sink on the server only while it answers.
    soundGate.built(this.video);
    hls.attachMedia(this.video);
  }

  private config(): Partial<HlsConfig> {
    // Buffers stay small: every second ahead or behind is memory (D13).
    const common: Partial<HlsConfig> = {
      enableWorker: true,
      autoStartLoad: false,
      capLevelToPlayerSize: false,
      maxBufferSize: 30 * 1000 * 1000,
      // Nothing reads metadata cues (ads are found in Rust). Their track's `data:` source
      // broke the CSP's media-src with an error for every stream.
      enableID3MetadataCues: false,
      enableEmsgMetadataCues: false,
      enableDateRangeMetadataCues: false,
      // V110-F96 A failing master playlist is not asked twice per start (see recheck.ts).
      manifestLoadPolicy: MANIFEST_POLICY,
    };
    if (!this.live) {
      return { ...common, backBufferLength: 20, maxBufferLength: 30, maxMaxBufferLength: 40, startPosition: this.startAt };
    }
    // V108-N24 A segment Twitch no longer has stays gone: no retries, it's skipped.
    if (this.replay) return { ...common, lowLatencyMode: false, ...dvrConfig(this.startAt), fragLoadPolicy: REPLAY_FRAG_POLICY };
    // V1061-03 The rewind VOD is an EVENT playlist: hls.js must not pull it to its edge.
    if (this.dvr) return { ...common, lowLatencyMode: false, ...dvrConfig(this.startAt) };
    // V1061-01 No hls.js catch-up rate: it does nothing without low latency mode (Q14 a). V108-LL2
    // steers the speed itself (steer.ts).
    return { ...common, lowLatencyMode: false, ...liveConfig(this.lowLatency, this.patience, this.reserve.hold(performance.now())) };
  }

  private apply(smooth: boolean): void {
    const hls = this.hls;
    if (!hls || this.audioNow || this.replay) return;
    const i = levelFor(hls.levels, this.choice as Quality, this.playerPx, this.away.low && settings.v.player.awayMode === 'lowest');
    if (i < 0) return;
    if (!smooth) {
      // A manual level keeps hls.js's own switching off.
      hls.startLevel = i;
      hls.loadLevel = i;
    } else if (i !== hls.loadLevel) {
      this.fresh(i);
      hls.nextLevel = i;
    }
  }

  /** V103-03 A live quality switched to is read afresh. hls.js keeps the playlist of a
   *  quality it left, and our proxy numbers each quality's segments only while it's
   *  served, so a quality back after a while looked as if no time had passed: hls.js put
   *  the stream minutes off and jumped there. Read afresh, it's lined up with the one
   *  playing by the segments' times. */
  private fresh(i: number): void {
    const hls = this.hls;
    if (!this.liveSrc || !hls || i === hls.currentLevel) return;
    const level = hls.levels[i];
    if (level) level.details = undefined;
  }

  /** V103-07 Played while held: loading starts now. Before the levels are read, they
   *  start it themselves. */
  private release(): void {
    if (!this.holding) return;
    this.holding = false;
    if (!this.hls?.levels.length) return;
    this.waiting = true;
    this.hls.startLoad(this.liveSrc ? -1 : this.startAt);
  }

  /** V103-03 Out of sight is hidden on the page and not in picture in picture; V107-H1
   *  or the whole page hidden. True when the quality came back. */
  private sight(): boolean {
    const out = outOfSight(this.hidden, this.pageHidden, document.pictureInPictureElement === this.video);
    // V108-P10 Out of sight it keeps more spare: late timers and the quality drop ran it dry.
    this.steer.away = out;
    this.out = out;
    if (out) this.away.hide();
    else if (this.away.show()) {
      if (this.audioAway) {
        // Back from audio only: the video track again, from the same spot.
        this.audioAway = false;
        if (!this.liveSrc) this.startAt = this.video.currentTime;
        void this.load();
      } else this.apply(true);
      return true;
    }
    return false;
  }

  /** Audio only: chosen, or by "Save resources" while out of sight. */
  private get audioNow(): boolean {
    // V108-N24 A replay is its own playlist, with no audio-only track.
    return !this.replay && (this.choice === 'audio' || this.audioAway);
  }

  /** V103-03 A minute out of sight: the lowest quality from the next segment on. What's
   *  loaded already plays out, nobody sees it. Audio only stays as it is. */
  private drop(): void {
    const hls = this.hls;
    const mode = settings.v.player.awayMode;
    if (!hls || this.audioNow || mode === 'off') return;
    // V108-N22 Audio only reloads with the audio track; the replay keeps what it has.
    if (mode === 'audio' && !this.replay) {
      this.audioAway = true;
      if (!this.liveSrc) this.startAt = this.video.currentTime;
      void this.load();
      return;
    }
    const i = lowestLevel(hls.levels);
    if (i < 0 || i === hls.loadLevel) return;
    this.fresh(i);
    hls.loadLevel = i;
  }

  /** L20 `play()` that, on Linux, shows the paused state when the system refuses sound without
   *  a click (WebKitGTK's autoplay policy): a press on play then plays. V116-17 (d) Every refusal
   *  is kept by name (`diag`); AbortError (a new source or seek replaced it) is expected and quiet. */
  private playNow(v: HTMLVideoElement = this.video): Promise<void> {
    if (this.held) {
      this.owed = owePlay(this.owed, true);
      return Promise.resolve();
    }
    return v.play().catch((e: unknown) => {
      const r = playRefusal(e);
      this.diag.refusals[r.name] = (this.diag.refusals[r.name] ?? 0) + 1;
      if (!r.quiet) this.diag.lastRefusal = { name: r.name, at: Date.now() };
      if (platform.os !== 'linux' || r.name !== 'NotAllowedError' || this.gone) return;
      this.waiting = false;
      if (!isPaused(this.st)) this.markPaused();
    });
  }

  /** V110-F83 One more media-error recovery, if the budget allows. */
  private recoverMedia(): boolean {
    // L148 A recovery reattaches the video (a teardown): once the sound server is back.
    if (soundGate.holdsLoad(this.video)) {
      this.owed = { ...this.owed, load: true };
      return true;
    }
    const next = recoverMedia(this.recovered, Date.now());
    if (!next) return false;
    this.recovered = next;
    // V119-08 hls.js's own recovery empties the video, which pauses it: that looked like the
    // user's pause, nothing loaded and every watch kept still, so the player stayed black. A
    // whole reload plays on (live at its edge, a recording where it was); paused, play reopens.
    if (this.live && isPaused(this.st)) {
      // The replay counts from the stream's start, not in its playlist.
      const at = this.replay ? this.time : this.st.pausedPos;
      this.st = { ...brokeWhilePaused(this.st), pausedPos: at };
      this.dropHls();
      return true;
    }
    // Not asked of the video: hls.js may have emptied it already. A jump pauses it on purpose.
    if (!this.leftPaused && !this.st.pendingPause && !this.holding && !(this.st.ownPause && this.video.paused)) {
      this.reloadHere(true);
      return true;
    }
    // V116-17 (e) The recovery reattaches and reloads: it owns the player until media is in
    // again, then the stall clock runs (no reopen on top of it).
    this.loaded = false;
    soundGate.built(this.video);
    this.hls?.recoverMediaError();
    return true;
  }

  /** V116-17 hls.js moved the play head itself (nudge, hole skip) or reported a stall. */
  private watchError(Hls: typeof HlsType, d: ErrorData): void {
    const E = Hls.ErrorDetails;
    if (d.details === E.BUFFER_NUDGE_ON_STALL || d.details === E.BUFFER_SEEK_OVER_HOLE) {
      this.watch.nudged(this.video.currentTime, performance.now());
      this.stallLog.skipped(performance.now());
    } else if (d.details === E.BUFFER_STALLED_ERROR) this.watch.counts.stalls++;
  }

  /** V116-17 Frames shown so far (decoded minus dropped), read once per check while this player
   *  shows and plays live video; null otherwise. Not requestVideoFrameCallback: it ran the page's
   *  frame loop at video rate (main thread task time +1.5 % of a core per tile, measured). */
  private shownFrames(): number | null {
    const v = this.video;
    if (this.out || this.audioNow || v.paused || typeof v.getVideoPlaybackQuality !== 'function') return null;
    // L164 Not on Linux: WebKitGTK's count isn't cumulative.
    return shownOf(platform.os === 'linux' ? null : v.getVideoPlaybackQuality(), platform.os);
  }

  private onError(Hls: typeof HlsType, d: ErrorData): void {
    if (this.skipGone(Hls, d)) return;
    // V119-08 hls.js resets the video itself after the first decode errors and calls them not fatal.
    if (!d.fatal && d.details === Hls.ErrorDetails.MEDIA_SOURCE_REQUIRES_RESET) {
      if (!this.recoverMedia()) this.fail('media');
      return;
    }
    if (!d.fatal) return;
    const code = d.response?.code ?? 0;
    if (d.type === Hls.ErrorTypes.NETWORK_ERROR && this.live && isPaused(this.st)) {
      // V1061-01 The session went away while paused (Rust sweeps unpolled ones): play reopens quietly.
      this.st = brokeWhilePaused(this.st);
      this.dropHls();
    } else if (d.type === Hls.ErrorTypes.NETWORK_ERROR && this.dvr) {
      // Q15 a That part of the rewind VOD is gone.
      this.note = 'That part isn’t available anymore. Back to live.';
      this.onreopen?.(null);
    } else if (d.type === Hls.ErrorTypes.NETWORK_ERROR) {
      // V113-17 Read from the XHR or (low latency) the fetch Response's header.
      this.fail(networkFailure(code, failReason(d.networkDetails), this.live));
    } else if (platform.os === 'linux' && (d.details === Hls.ErrorDetails.MANIFEST_INCOMPATIBLE_CODECS_ERROR || d.details === Hls.ErrorDetails.BUFFER_INCOMPATIBLE_CODECS_ERROR)) {
      this.fail('codecs');
    } else if (d.type !== Hls.ErrorTypes.MEDIA_ERROR || !this.recoverMedia()) {
      this.fail('media');
    }
  }

  /** V108-N24 A replay segment Twitch no longer has (404, 410): the replay learns of it and
   *  plays on from the next one, live after the last. One ahead of the play head waits until
   *  it gets there: what's buffered before it plays first. */
  private skipGone(Hls: typeof HlsType, d: ErrorData): boolean {
    const code = d.response?.code ?? 0;
    const sn = d.frag?.sn;
    if (!this.replay || d.details !== Hls.ErrorDetails.FRAG_LOAD_ERROR || !isGone(code) || typeof sn !== 'number') return false;
    if (this.skipping) return true;
    this.skipping = true;
    if (d.frag?.url) this.ongone?.(d.frag.url);
    this.goneAhead = { start: d.frag?.start ?? 0, next: nextAfter(this.pieces(), sn, this.origin) };
    this.checkGone();
    return true;
  }

  /** V108-N24 The play head reached the missing segment: on from the next one (or from
   *  where a seek past it went). */
  private checkGone(): void {
    const g = this.goneAhead;
    const v = this.video;
    if (!g || !goneDue(v.currentTime, rangeEnd(v.buffered, v.currentTime), g.start)) return;
    this.goneAhead = null;
    this.onreopen?.(g.next === null ? null : Math.max(g.next, this.time));
  }

  /** V108-N24 The replay's segments. */
  private pieces(): Piece[] {
    return this.hls?.levels[0]?.details?.fragments ?? [];
  }

  private fail(f: Failure): void {
    this.failure = this.live || f !== 'offline' ? f : 'gone';
    this.waiting = false;
    // v1.07 The video lost its source without a pause event: it no longer plays.
    this.playing = false;
    this.st = failed(this.st);
    this.dropHls();
  }

  /** The live playlist plays (not the rewind VOD). */
  private get liveSrc(): boolean {
    return this.live && !this.dvr;
  }

  /** K3 The delay changed with video buffered: everything buffered goes and loading starts
   *  again at the play head, so nothing plays with the old delay and no hole is left. That's
   *  hls.js's immediate switch to the level it loads (levels are always set by hand here):
   *  it aborts the segment loading, flushes both buffers and refetches from the play head;
   *  the playlists go on. The element isn't paused or seeked (the U11 flags stay), live
   *  keeps its spot. A paused player loads one segment, then stops buffering again. False
   *  while loading is off (held, or stopped after a long pause): the next append resyncs. */
  private resync(hls: HlsType): boolean {
    const H = this.H;
    if (this.hls !== hls || !H || !hls.loadingEnabled || hls.loadLevel < 0) return false;
    const v = this.video;
    // L152 Linux: not in the first second played. The output latency shows up just after the
    // start, and the flush then restarted the stream it had just started; the delay is taken
    // on by the next appends instead.
    if (platform.os === 'linux' && justStarted(v.played)) return false;
    if (!hls.bufferingEnabled) {
      hls.resumeBuffering();
      // rd-2 Only a pause that is still on: a jump after the play pauses the element too, and
      // stopping its buffering there left the jump waiting for a canplay that never came.
      hls.once(H.Events.FRAG_BUFFERED, () => {
        if (this.hls === hls && v.paused && isPaused(this.st)) hls.pauseBuffering();
      });
    }
    hls.currentLevel = hls.loadLevel;
    return true;
  }

  /** Pauses for our own reasons: the pause event isn't the user's. */
  private quietPause(): void {
    // L148 Skipped while the sound server doesn't answer: what it served (a swap) waits too.
    if (this.video.paused || this.held) return;
    this.st = ownPaused(this.st);
    this.video.pause();
  }

  /** V1061-01 Q16 a Paused live: only the playlists keep loading, 10 min later nothing. */
  private onPause(): void {
    this.playing = false;
    if (!this.st.ownPause && this.video.paused && !this.video.ended && !this.waiting) this.leftPaused = true;
    const r = userPause(this.st, { videoPaused: this.video.paused, live: this.live, holding: this.holding });
    this.st = r.s;
    // The user paused between a swap's play and its first frame: the swap ends paused. Left
    // waiting, `swapping` hid the behind readout and the jump blocked the way back to live.
    if (r.wasJumping) this.waiting = false;
    if (r.mark) this.markPaused();
  }

  /** A pause that is the user's: the playlists keep loading, later nothing. `pos`: where it
   *  stands, when the element isn't there yet (a rewind VOD reopened while paused). */
  private markPaused(pos = this.video.currentTime): void {
    this.st = paused(this.st, performance.now(), pos);
    this.hls?.pauseBuffering();
    // d-1 No pull to the edge while paused, and the readout counts up from here.
    this.behindAtPause = this.liveSrc ? this.behind : null;
    this.edgePull(false);
    clearInterval(this.pauseTick);
    if (this.behindAtPause !== null) this.pauseTick = setInterval(() => this.tick(), 1000);
    clearTimeout(this.stopTimer);
    this.stopTimer = setTimeout(() => {
      this.hls?.stopLoad();
      this.st = timedOut(this.st);
    }, PAUSE_STOP_MS);
  }

  /** d-1 A play (or a new source): hls.js keeps it near the edge again, the readout follows the video. */
  private unhold(): void {
    clearInterval(this.pauseTick);
    this.behindAtPause = null;
    this.edgePull(true);
  }

  /** d-1 Whether hls.js may pull a lagging live video to the edge. */
  private edgePull(on: boolean): void {
    if (this.hls && this.liveSrc) this.hls.config.liveMaxLatencyDuration = maxLatency(this.lowLatency, !on || !this.pulling, this.reserve.hold(performance.now()));
  }

  /** V118-103 Where it plays from the listed end follows the reserve; paused, the pull stays off. */
  private aim(): void {
    if (!this.hls || !this.liveSrc || !this.lowLatency) return;
    const now = performance.now();
    this.steer.kept = this.reserve.spare(now);
    this.hls.config.liveSyncDuration = syncDistance(true, this.reserve.hold(now));
    if (this.behindAtPause === null) this.edgePull(true);
  }

  /** Plays that skip `resume()` (picture in picture, media session) still go where it decides. */
  private onPlay(): void {
    if (this.holding) return this.release();
    const r = playedWhilePaused(this.st, { live: this.live, hasHls: !!this.hls, dvr: this.dvr, now: performance.now() });
    if (r.step === 'none') return;
    if (r.step === 'keep') {
      // 'stay': a rewind plays on where it was.
      clearTimeout(this.stopTimer);
      this.st = r.s;
      this.hls?.resumeBuffering();
      return;
    }
    this.quietPause();
    void this.resume();
  }

  private onCanplay(): void {
    this.waiting = false;
    const c = canplayCheck(this.st);
    this.st = c.s;
    if (!c.check) return;
    // Research s.7 #5: `startPosition` on an EVENT playlist isn't sure to hold.
    if (this.held) return;
    if (Math.abs(this.video.currentTime - this.startAt) > 2) this.video.currentTime = this.startAt;
  }

  /** h3 The play head reached a torn fragment: a new instance on this session plays on from
   *  there, like a fresh open (the old one would freeze, then jump back). */
  private checkTorn(): void {
    const v = this.video;
    if (!this.liveSrc || !this.hls || v.paused || !tornDue(this.tornAt, v.currentTime)) return;
    this.tornAt = null;
    this.quietPause();
    void this.load();
  }

  /** V1061-01..03 Where the player is and how far behind live. */
  private tick(): void {
    const v = this.video;
    this.checkTorn();
    this.checkGone();
    // A swap shows the asked-for spot until the new source plays; after a failure the last spot stays.
    if (!this.swapping && !this.failure) {
      const end = rangeEnd(v.buffered, v.currentTime);
      // V108-N24 The replay counts from the stream's start, by the segments' dates.
      const date = this.replay ? dateAt(this.pieces(), v.currentTime) : null;
      if (!this.replay) {
        this.time = v.currentTime;
        this.bufferedEnd = end ?? 0;
        this.lastAhead = end === null ? 0 : end - v.currentTime;
      } else if (date !== null) {
        this.time = (date - this.origin) / 1000;
        this.bufferedEnd = end === null ? this.time : this.time + (end - v.currentTime);
      }
    }
    const h = this.hls;
    if (!this.liveSrc || !h || this.swapping) {
      this.sync = null;
      this.behind = null;
      if (this.gain) this.gain = 0;
      this.unsteer();
      return;
    }
    this.sync = h.liveSyncPosition;
    const held = this.behindAtPause !== null && v.paused && isPaused(this.st);
    this.behind = held ? pausedBehind(this.behindAtPause, performance.now() - this.st.pausedAt) : behindLive(this.sync, v.currentTime);
    this.atLive = liveState(this.atLive ? 'live' : 'behind', this.behind) === 'live';
    const jump = this.edgeStep(rangeEnd(v.buffered, v.currentTime));
    // Whole tenths: the button reads it, a state write per timeupdate for nothing otherwise.
    const g = held ? 0 : Math.round(liveGain(this.behind, jump) * 10) / 10;
    if (g !== this.gain) this.gain = g;
    this.steerRate();
  }

  /** V116-40 It stopped while playing live (not a seek, a pause or the start): a stall begins. */
  private beginStall(): void {
    const v = this.video;
    if (!this.liveSrc || this.replay || !this.played || v.seeking || v.paused || this.adBreak || this.holding || !this.hls) return;
    watchLongTasks();
    step('stall', this.lastAhead * 1000);
    this.stallLog.begin({ at: performance.now(), buf: this.lastAhead, rate: v.playbackRate, margin: this.steer.margin, endSn: this.endSn });
  }

  /** V116-40 It plays again: one line if the stall was long enough. */
  private endStall(): void {
    if (!this.stallLog.open) return;
    // V118-103 Out of sight the page's own timers run late: no word on the stream.
    if (!this.out && !this.pageHidden) {
      this.reserve.stopped(this.stallLog.lasted(performance.now()), performance.now());
      this.aim();
    }
    const hls = this.hls;
    const lvl = hls?.levels[hls.currentLevel];
    const line = this.stallLog.end(
      {
        at: performance.now(),
        endSn: this.endSn,
        quality: lvl ? (lvl.height ? levelName(lvl) : 'audio') : '?',
        live: hls ? broadcastLatency(Date.now(), hls.playingDate?.getTime()) : null,
        visible: !this.out && !this.pageHidden,
      },
      longTasks(),
    );
    if (line && this.session) this.onstall?.(this.session.id, line);
  }

  /** V108-LL2 Low latency at live: the speed creeps it closer while the buffer has spare seconds
   *  and eases off when it runs thin (steer.ts). Anything else plays at 1x. */
  private steerRate(): void {
    const v = this.video;
    const on = this.lowLatency && steersSpeed() && !v.paused && !v.seeking && !this.waiting && !this.adBreak && !this.holding && this.atLive && !isJumping(this.st);
    if (!on) return this.unsteer();
    const end = rangeEnd(v.buffered, v.currentTime);
    if (end === null) return this.unsteer();
    const rate = this.steer.step(performance.now() / 1000, end - v.currentTime);
    if (v.playbackRate !== rate) v.playbackRate = rate;
  }

  private unsteer(): void {
    if (this.steer.rate === 1 && this.video.playbackRate === 1) return this.steer.reset();
    this.steer.reset();
    // Only the live player steers; a VOD's own speed is left alone.
    if (this.live) this.video.playbackRate = 1;
  }

  /** d-4 Once a second while live. */
  /** V119-07 A recording (or the rewind) that stands still with its video loaded. */
  private checkVod(): void {
    const v = this.video;
    const wants = !!this.session && !this.liveSrc && !isPaused(this.st) && !this.st.pendingPause && !this.holding && !this.failure && !this.adBreak && !this.outputHangs;
    const free = !this.held && !this.owed.load && !v.paused && !v.ended;
    const ahead = (rangeEnd(v.buffered, v.currentTime) ?? 0) - v.currentTime;
    if (!this.vodStall.look(v.currentTime, wants && free && ahead >= VOD_AHEAD_S)) return;
    rec('vod-still', { at: Math.round(v.currentTime), ready: v.readyState, seeking: v.seeking });
    this.reloadHere();
  }

  /** V119-07/08 A new source at the play head. */
  private reloadHere(again = false): void {
    // Before its first picture the video stands at 0, not where it was asked to start.
    if (!this.liveSrc && this.played) this.startAt = this.video.currentTime;
    // Ours in any case: when hls.js emptied the video itself, its pause event is still to come.
    if (!this.held) {
      this.st = ownPaused(this.st);
      this.video.pause();
    }
    void this.load(again);
  }

  private checkStall(): void {
    const v = this.video;
    const active = !!this.session && this.liveSrc && !isPaused(this.st) && !this.st.pendingPause && !this.holding && !this.failure && !this.adBreak && !this.outputHangs;
    const ready = !v.paused && !v.seeking && v.readyState >= 3;
    const date = this.hls?.playingDate?.getTime() ?? null;
    const now = performance.now();
    // V116-17 (a, b) Play is what the clock did since the last check (events, not this sample),
    // seeks left out; readyState is only context. Frames count when counted at both ends.
    this.watch.time(v.currentTime, now, v.seeking, v.playbackRate);
    const shown = this.shownFrames();
    const counted = shown !== null && this.framesAt !== null;
    // A new source starts its count at 0.
    this.watch.frames = counted ? Math.max(0, shown - this.framesAt!) : 0;
    const took = this.watch.take(counted);
    this.framesAt = shown;
    // L148 No reopen while the sound server doesn't answer (it tears the player down): the
    // picture holds still until it's back. L165 Nor while the gate owes this player its source
    // (a reopen only owed it again, and asked Twitch for a new session every 75 s).
    const r = stallStep(this.stall, {
      now,
      pos: v.currentTime,
      active: active && !this.held && !this.owed.load,
      ready,
      date,
      edge: this.edgeDate,
      clock: took.clock,
      frames: took.frames,
      loading: !this.loaded,
    });
    this.stall = r.s;
    this.steadyPull(active && now - r.s.at >= STILL_MS);
    this.buffering = active && !this.stalled && r.action === 'none' && !r.s.stalled && now - r.s.at >= BUFFER_NOTE_MS;
    if (r.action === 'clear') {
      this.stalled = false;
      if (this.stallTries > 0 && active) this.logStall('cleared');
      this.stallTries = 0;
    }
    // V118-112 Hangs with seconds loaded (Linux): a new instance on this session, live like a fresh open.
    if (platform.os === 'linux' && active && this.loaded && !this.stalled && r.action === 'none' && !this.held) {
      const ahead = (rangeEnd(v.buffered, v.currentTime) ?? v.currentTime) - v.currentTime;
      if (isStuck(now - r.s.at, ahead, this.stuckAt === null ? null : now - this.stuckAt)) {
        this.stuckAt = now;
        this.logStall('again');
        this.quietPause();
        return void this.load();
      }
    }
    if (r.action !== 'retry') return;
    this.stalled = true;
    // L159 A jump to live first, then reopens; gives up once the stream plainly goes on without it.
    const step = rung(this.stallTries, this.edgeDate !== null && r.s.frontier !== null ? this.edgeDate - r.s.frontier : null);
    this.logStall(step);
    this.stallTries++;
    if (step === 'giveup') return this.giveUp();
    if (step === 'seek' && this.hls) void this.toLive(true);
    else {
      // V116-17 (c) The reopen is a start: it gets the loader's time before the next try. The
      // seek above keeps the media it has, so `loaded` stays.
      this.loaded = false;
      this.onreopen?.(null);
    }
  }

  /** L159 The stall's step and the player's state, to logs/player.log through Rust. */
  private logStall(step: Rung | 'cleared' | 'again'): void {
    const v = this.video;
    const hls = this.hls;
    const lv = hls && this.level >= 0 ? hls.levels[this.level] : undefined;
    const q = typeof v.getVideoPlaybackQuality === 'function' ? v.getVideoPlaybackQuality() : null;
    const line = stallLine({
      step,
      tries: this.stallTries,
      readyState: v.readyState,
      networkState: v.networkState,
      pos: v.currentTime,
      ahead: Math.max(0, (rangeEnd(v.buffered, v.currentTime) ?? v.currentTime) - v.currentTime),
      grew: this.edgeDate !== null && this.stall.frontier !== null ? this.edgeDate - this.stall.frontier : null,
      error: v.error ? { code: v.error.code, message: v.error.message } : null,
      hls: this.lastErr,
      level: lv ? `${lv.height}p ${lv.videoCodec ?? ''}`.trim() : '',
      dropped: q ? { dropped: q.droppedVideoFrames, total: q.totalVideoFrames } : null,
      lowLatency: this.lowLatency,
      loader: loaderFacts(hls, performance.now()),
    });
    void playerIpc.log(line).catch(() => {});
  }

  /** L159 Every try spent while the stream went on: stop, say why, Try again restarts. */
  private giveUp(): void {
    const v = this.video;
    const ahead = Math.max(0, (rangeEnd(v.buffered, v.currentTime) ?? v.currentTime) - v.currentTime);
    this.stallReason = stallReason(v.error ? { code: v.error.code, message: v.error.message } : null, v.readyState, ahead);
    this.stalled = false;
    this.stallTries = 0;
    this.fail('stalled');
  }

  /** L147 On Linux hls.js doesn't pull the play head to the edge while it stands still and
   *  should play: that seek is what hung the page once a stalled sound server stopped the clock
   *  (the latency grew past its max). Moving again, it may; the Live button works as before. */
  private steadyPull(still: boolean): void {
    const pulling = !(platform.os === 'linux' && still);
    if (pulling === this.pulling) return;
    this.pulling = pulling;
    if (!this.video.paused) this.edgePull(true);
  }

  /** Resolves true on the next playlist update, false after `ms`. */
  private levelUpdate(hls: HlsType, ms: number): Promise<boolean> {
    const H = this.H;
    if (!H) return Promise.resolve(false);
    return new Promise((done) => {
      const f = () => {
        clearTimeout(t);
        done(true);
      };
      const t = setTimeout(() => {
        hls.off(H.Events.LEVEL_UPDATED, f);
        done(false);
      }, ms);
      hls.once(H.Events.LEVEL_UPDATED, f);
    });
  }
}

/** L147 Standing still this long (ms) while it should play: no pull to the edge. */
const STILL_MS = 2000;

/** qd-2 A live playlist older than this is waited for before going live (Twitch reloads every 2-6 s). */
const STALE_PLAYLIST_MS = 15_000;
/** qd-2 Older than this, the sync point falls short of live (sync 8 s − target duration 6 s). */
const FRESH_PLAYLIST_MS = 1500;

/** qd-2 Reloads the playing quality's live playlist now, not at hls.js's next turn (a paused
 *  player's comes once a target duration, 6 s on Twitch). hls.js has no public call for it:
 *  false when its insides changed, then the old playlist does. */
function reloadNow(hls: HlsType): boolean {
  const lc = (hls as unknown as { levelController?: { loadPlaylist?: () => void } }).levelController;
  const details = hls.levels[hls.loadLevel]?.details;
  if (typeof lc?.loadPlaylist !== 'function' || !details?.live) return false;
  details.requestScheduled = 0;
  lc.loadPlaylist();
  return true;
}

/** V108-N24 The replay's segment loads: timeouts retry as usual, a 4xx never does (a 404 or
 *  410 is skipped, see `skipGone`; any other ends the replay). */
const REPLAY_FRAG_POLICY: HlsConfig['fragLoadPolicy'] = {
  default: {
    maxTimeToFirstByteMs: 10_000,
    maxLoadTimeMs: 120_000,
    timeoutRetry: { maxNumRetry: 4, retryDelayMs: 0, maxRetryDelayMs: 0 },
    errorRetry: {
      maxNumRetry: 6,
      retryDelayMs: 1000,
      maxRetryDelayMs: 8000,
      shouldRetry: (_c, _n, _timeout, res, retry) => retry && !isClientError(res?.code ?? 0),
    },
  },
};

const isClientError = (code: number): boolean => code >= 400 && code < 500;

/** Resolves true on `ev`, false after `ms`, the listener removed either way. */
function waitFor(el: EventTarget, ev: string, ms: number): Promise<boolean> {
  return new Promise((done) => {
    const f = (came: boolean) => {
      clearTimeout(t);
      el.removeEventListener(ev, on);
      done(came);
    };
    const on = () => f(true);
    const t = setTimeout(() => f(false), ms);
    el.addEventListener(ev, on);
  });
}

