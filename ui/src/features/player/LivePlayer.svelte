<!-- A live stream (1.1) with the ad filter (1.2) behind it in Rust. Plays with the tile's
     account when it has a GQL sign-in (D19). Volume is kept per tile. While the channel's
     pages show it plays small in a corner, dragged to any corner (P4, V101-25). -->
<script lang="ts">
  import { onDestroy, tick, untrack } from 'svelte';

  import Avatar from '../../components/Avatar.svelte';
  import ConfirmCallout from '../../components/ConfirmCallout.svelte';
  import Icon from '../../components/Icon.svelte';
  import { tooltip } from '../../components/tooltip.svelte';
  import { useClipArm } from './clipArm.svelte';
  import type { AdState } from '../../ipc/bindings/AdState';
  import { AD_NOTE, adClock, endsAt, msLeft } from './adCountdown';
  import type { ChannelInfo } from '../../ipc/bindings/ChannelInfo';
  import type { Corner } from '../../ipc/bindings/Corner';
  import type { PlayerSession } from '../../ipc/bindings/PlayerSession';
  import type { Tile } from '../../ipc/bindings/Tile';
  import { playerIpc } from '../../ipc/player';
  import { accounts } from '../../lib/accounts.svelte';
  import { NEEDS_TEXT } from '../../lib/gate';
  import { gate } from '../../lib/gate.svelte';
  import type { TokenKind } from '../../ipc/bindings/TokenKind';
  import { bindingOf } from '../../lib/hotkeys.svelte';
  import { latest } from '../../lib/latest';
  import { BASE, reduced } from '../../lib/motion';
  import { platform } from '../../lib/platform';
  import { settings } from '../../lib/settings.svelte';
  import { toast } from '../../lib/toast.svelte';
  import Celebration from './Celebration.svelte';
  import { Engine } from './engine.svelte';
  import { FREEZE_TEXT, freezeHold } from './freezeHold.svelte';
  import LiveButton from './LiveButton.svelte';
  import LatencyStat from './LatencyStat.svelte';
  import { again, type Was } from './again';
  import { DVR_GAP } from './liveEdge';
  import { behindText } from './liveKeys';
  import { clipLiveAt, clipMaking, clipVideoAt } from './clipMake.svelte';
  import { playerEntries } from './entries';
  import type { MomentRow } from './menu';
  import { canGoThere, hereClip, marks as momentMarks, momentClip, momentText, newest, playingOffset, secsOf } from './moments';
  import { MomentsFeed } from './momentsFeed.svelte';
  import { clock } from './time';
  import { playerReloads } from '../tabs/reload';
  import { playerFullscreen } from './players.svelte';
  import { type Choice, qualityOptions } from './quality';
  // captions-ui
  import { notifyEvents } from '../../ipc/notify';
  import { captions } from '../captions/captions.svelte';
  import { feed } from '../captions/feed';
  import { globalLook, saveDefaults, saveTile } from '../captions/preferences';
  import CcButton from '../captions/CcButton.svelte';
  import CaptionOverlay from '../captions/CaptionOverlay.svelte';
  import { notice } from '../captions/captionText';
  import { accurateInstalled } from '../captions/onDevice.svelte';
  import { quality } from '../captions/preferences';
  import GearButton from './GearButton.svelte';
  import Shell from './Shell.svelte';
  import Stats from './Stats.svelte';
  import { rememberStats, statsWanted } from './statsPref';
  import { graphLost } from './graphLost.svelte';
  import { HUNG_TEXT } from './hungOutput';
  import { useHungOutput } from './hungOutput.svelte';
  import { useSound } from './sound.svelte';
  import { watchPip, copyText, openLink, pipFor, playerKeys } from './tools';
  import Volume from './Volume.svelte';
  import Loading from '../../components/Loading.svelte';
  import PipNotice from './PipNotice.svelte';
  import { Rewind } from './rewind.svelte';
  import SeekBar from './SeekBar.svelte';
  import { BUFFER_TEXT, CODECS_TEXT, STALL_TEXT } from './stall';
  import { offlineDelay, recheckDelay } from './recheck';
  import { everyShown, onShown, pageHidden } from '../../lib/awake';
  import { tabs } from '../tabs/tabs.svelte';
  import { audioFocus } from '../tabs/audioFocus.svelte';
  import { livePosition } from '../stats/position';
  import { trackPlayer } from '../stats/watch.svelte';
  import { whoName } from '../../lib/who.svelte';

  interface Props {
    tile: Tile;
    info: ChannelInfo | undefined;
    /** 1.20 A clip or story plays over it: silent meanwhile. */
    hushed?: boolean;
    /** P4 Small in a corner while the channel's pages show. */
    mini?: boolean;
    onexpand?: () => void;
    onclose?: () => void;
    /** 1.58 Pops the chat out, when the tile shows both. */
    onpopchat?: () => void;
    /** P9 V109-F73 `at`: where the frame on screen is in the broadcast (s), null when unknown. */
    onclip?: (at: number | null) => void;
    /** V102-08 Why clipping is off here, e.g. an anonymous tab: the button shows greyed. */
    clipOff?: string | null;
    /** V111-47 With clipOff: the sign-in that would turn clipping on; the button adds it. */
    clipFix?: { kind: TokenKind; account: string } | null;
    /** V103-07 Another player plays this stream: this one starts paused (and its tile muted). */
    held?: boolean;
    /** Over a listing page: a top corner sits below its filter bar. */
    listing?: boolean;
  }

  let { tile, info, hushed = false, mini = false, onexpand, onclose, onpopchat, onclip, clipOff = null, clipFix = null, held = false, listing = false }: Props = $props();

  let video = $state<HTMLVideoElement>();
  // captions-ui
  // captions pass 2: the real feed taps this player's video.
  const cc = captions(() => tile, globalLook, () => video, feed(() => video?.currentTime ?? 0, () => video), saveTile, saveDefaults);
  // captions pass 4: a stream without sound says so on the picture instead of staying blank.
  // captions pass 5: and while the High accuracy model loads.
  const ccNotice = $derived(notice(cc.status, quality() === 'accurate' && accurateInstalled()));
  const captionSettings = () => void notifyEvents.open({ kind: 'settings', page: 'captions' });
  let shell = $state<Shell>();
  let engine = $state<Engine>();
  /** L146 Held because the page came back from a freeze, not because it plays elsewhere. */
  let frozeHeld = $state(false);
  let session: PlayerSession | null = null;
  /** V108-N24 The live session playing (also while its replay plays), null on the rewind VOD. */
  let liveId: string | null = null;
  /** V108-N24 This player's replay: kept across its sessions while the channel stays. */
  const replayKey = crypto.randomUUID();
  let ad = $state<AdState>('none');
  // V110-U64 Remembered per tile.
  let stats = $state(false);
  const setStats = (on: boolean) => {
    stats = on;
    rememberStats(tile.id, on);
  };
  $effect(() => {
    stats = statsWanted(tile.id);
  });
  let tries = 0;
  // V110-F83 Offline rechecks that found it still offline (15, 30, 60 s apart).
  let offlineMisses = 0;
  let retry: ReturnType<typeof setTimeout> | undefined;

  // svelte-ignore state_referenced_locally
  const sound = useSound(() => tile, () => hushed, true);
  const hung = useHungOutput(() => video, sound);

  // V110-U57 When a cut-out break ends on this clock, and the clock the note reads.
  let adEnd = $state<number | null>(null);
  let adNow = $state(Date.now());
  const adLeft = $derived(msLeft(adEnd, adNow));
  const stopAds = playerIpc.onAds((id, state, leftMs) => {
    if (id !== session?.id) return;
    ad = state;
    adEnd = state === 'waiting' ? endsAt(leftMs, Date.now()) : null;
    adNow = Date.now();
  });
  // Once a second while there's a countdown; the text just changes, nothing moves.
  $effect(() => {
    if (adEnd === null) return;
    return everyShown(() => (adNow = Date.now()), 1000);
  });

  // Rust hands out a new tile object on every tab edit (volume, sizes): only these
  // values restart the stream.
  const login = $derived(tile.channel.login);
  const account = $derived(tile.account);
  // L153 Not on a Linux media stack that breaks on it (the AppImage's): plays as with it off.
  const lowLatency = $derived(settings.v.player.lowLatency && platform.lowLatency);

  /** V118-105 */
  let was: Was<Choice> | null = null;
  $effect(() => {
    const v = video;
    if (!v) return;
    const ll = lowLatency;
    const l = login;
    const a = account;
    // V116-20 Only the four above restart the stream. What the engine and `start` read on the
    // way (the rewind's mode and VOD, the setting's quality, `held`) isn't tracked: the rewind
    // settling right after the start ran this again and opened the stream twice in the same second.
    return untrack(() => {
      const e = new Engine(v, true, ll);
      engine = e;
      // V1061-01 Play after a long pause, or a swept session, opens the stream afresh.
      e.onreopen = (at) => void start(e, e.choice, login, account, false, at);
      // V108-N24 A segment Twitch lost is skipped.
      e.ongone = (uri) => {
        if (liveId) void playerIpc.replayGone(liveId, uri);
      };
      // V116-40 Live stalls over 300 ms go to logs\player.log.
      e.onstall = (id, line) => void playerIpc.stall(id, line);
      // The setting is where new players start; a change doesn't restart this one.
      // L146 Right after a hang restart it starts held too, with its own note.
      frozeHeld = freezeHold.on && !held;
      const key = `${l} ${a}`;
      const old = again(was, key);
      const hold = held || freezeHold.on;
      e.landPaused = !hold && !!old?.paused;
      void start(e, old?.choice ?? settings.v.player.quality, l, a, hold);
      const ro = new ResizeObserver(([entry]) => e.fit(entry.contentRect.height * devicePixelRatio));
      ro.observe(v);
      return () => {
        ro.disconnect();
        // A start still on its way must not attach to this engine, or leave its session open.
        starts.cancel();
        if (e.started) was = { key, choice: e.choice, paused: e.leftPaused };
        e.destroy();
      };
    });
  });

  $effect(() => {
    if (video) sound.apply(video);
  });
  $effect(() => video && sound.attach(video));

  // Network trouble: a fresh session, three times, then a button. A rewound one tries the same spot.
  $effect(() => {
    if (engine?.failure !== 'network' || tries >= 3) return;
    const t = (retry = setTimeout(() => engine && void start(engine, engine.choice, login, account, false, engine.dvr ? engine.time : null), 3000 * ++tries));
    // L1 Never a second timer: one left behind could start a stream after this player is gone.
    return () => clearTimeout(t);
  });
  // v1.07 Playing again: the next drop gets its three tries too (three blips in a long
  // session used to leave only the button).
  $effect(() => {
    if (engine?.playing) {
      // L146 Played: players opened from now on start as usual.
      if (frozeHeld) untrack(() => freezeHold.done());
      tries = 0;
      offlineMisses = 0;
      checking = false;
      quiet = false;
    }
  });

  // v1.07 Offline while Twitch still lists the stream (a dropped connection, a restart): look
  // again every 15 s, quietly. It used to stay "went offline" until the tab was reopened.
  let checking = $state(false);
  // V107-Md The same after the quick network retries: Twitch lists the stream, so look again every 15 s.
  let quiet = $state(false);
  let hiddenNow = $state(pageHidden());
  $effect(() => onShown((h) => (hiddenNow = h)));
  $effect(() => {
    const e = engine;
    if (e?.failure && e.failure !== 'network') quiet = false;
    const wait = recheckDelay({ failure: e?.failure ?? null, tries, listed: !!info?.stream, hidden: hiddenNow });
    if (!e || wait === null) return;
    const t = setTimeout(() => {
      quiet = true;
      void start(e, e.choice, login, account);
    }, wait);
    return () => clearTimeout(t);
  });
  $effect(() => {
    const e = engine;
    if (e?.failure && e.failure !== 'offline') checking = false;
    if (!e || e.failure !== 'offline' || !info?.stream) return;
    // V110-F83 A hidden window waits; it looks again when shown.
    const wait = offlineDelay(offlineMisses, hiddenNow);
    if (wait === null) return;
    const t = setTimeout(() => {
      checking = true;
      offlineMisses += 1;
      void start(e, e.choice, login, account);
    }, wait);
    return () => clearTimeout(t);
  });

  // V1061-03 Twitch's Stream Rewind, where Twitch allows it.
  const rewindHost = {
    engine: () => engine,
    open: (at: number | null) => (engine ? start(engine, engine.choice, login, account, false, at) : Promise.resolve()),
    liveId: () => liveId,
  };
  let rewindLogin = untrack(() => login);
  let rewind = $state.raw(new Rewind(rewindHost, rewindLogin));
  // A tab can change channel in place: the rewind follows (its VOD belongs to the old one).
  $effect(() => {
    const l = login;
    untrack(() => {
      if (l === rewindLogin) return;
      rewindLogin = l;
      rewind.destroy();
      rewind = new Rewind(rewindHost, l);
    });
  });
  $effect(() => {
    const r = rewind;
    const o = {
      account,
      startedAt: info?.stream?.startedAt ?? null,
      enabled: settings.v.player.liveRewind,
      replay: settings.v.player.replayMinutes,
    };
    untrack(() => r.watch(o));
  });
  // V115-ST3 Watch stats: nothing runs while they're off.
  trackPlayer(() => {
    const stream = info?.stream;
    if (!video || !stream) return null;
    const e = engine;
    const r = rewind;
    return {
      video,
      kind: 'live',
      channel: { ...tile.channel, avatar: info?.avatar ?? null },
      category: stream.game,
      startedAt: stream.startedAt,
      title: stream.title,
      vodId: r.vodId,
      stalled: !!e?.stalled,
      position: () => livePosition(e, r, stream.startedAt),
    };
  });
  // Q21 a An offline player drops the chat bar now, not on the next clock tick.
  $effect(() => {
    if (engine?.failure !== 'offline') return;
    const r = rewind;
    untrack(() => r.mark());
  });
  // Q22 b
  $effect(() => {
    const r = rewind;
    const h = hushed;
    untrack(() => r.hush(h));
  });
  // Short notes from the engine show as the readout.
  $effect(() => {
    const e = engine;
    const n = e?.note;
    if (!e || !n) return;
    untrack(() => shell?.say(n));
    e.note = null;
  });
  // d-4 An ad break waits on purpose: no stall.
  $effect(() => {
    if (engine) engine.adBreak = ad === 'waiting';
  });
  $effect(() => {
    if (engine) engine.outputHangs = hung.on;
  });
  // Q14 a The spinner only after 300 ms: a quick swap or start shows none.
  let slow = $state(false);
  $effect(() => {
    if (!engine?.waiting) {
      slow = false;
      return;
    }
    const t = setTimeout(() => (slow = true), 300);
    return () => clearTimeout(t);
  });

  // V108-N25 Moments the chat found: ticks on the bar and a list in the menu.
  const momentFeed = new MomentsFeed();
  $effect(() => momentFeed.follow(login));
  const startedMs = $derived(info?.stream?.startedAt ? Date.parse(info.stream.startedAt) : null);
  const goSource = $derived({ on: rewind.on, min: rewind.min, uptime: rewind.uptime });
  const barMarks = $derived(momentMarks(momentFeed.list, startedMs, goSource, rewind.start));
  /** The tab's account when it may clip (a moment's clip is a click, as the clip button). */
  // A moment's clip needs a GQL sign-in (clips.rs), which Helix-only accounts lack.
  const clipper = $derived(tile.account && accounts.can('clips', tile.account) && accounts.hasGql(tile.account) ? tile.account : null);

  /** V108-N25 The moment's clip: live while in reach, else from the archive video; none when neither. */
  function clipFor(secs: number | null): (() => void) | undefined {
    if (secs === null || !clipper || !info?.stream) return undefined;
    const plan = momentClip(secs, rewind.uptime, rewind.vodId);
    if (!plan) return undefined;
    return plan.kind === 'live'
      ? () => void clipLiveAt(tile, clipper, tile.channel.id, plan.offset)
      : () => void clipVideoAt(tile, clipper, tile.channel.id, plan.video, plan.offset);
  }

  /** V108-N25 The clip button while rewound (the rewind VOD or the N24 replay) clips where the
   *  player is, not the live edge: live while in reach, else from the archive video. */
  function clipHere() {
    if (failure) return;
    if (!rewind.inVod) return onclip?.(playingOffset(engine?.playingDate ?? null, rewind.origin));
    const plan = clipper ? hereClip(rewind.pos, rewind.uptime, rewind.vodId) : null;
    if (!clipper || !plan) {
      // V111-47 With no extra features the reason is the sign-in, not the distance.
      if (!clipper && tile.account && !accounts.hasGql(tile.account)) {
        const who = tile.account;
        toast.info(NEEDS_TEXT.gql.replace(/^Needs/, 'Clipping a moment needs'), { action: { label: 'Add', run: () => gate.ask('gql', who) } });
      } else toast.info('Can’t clip that far back. Go live to clip.');
      return;
    }
    if (plan.kind === 'live') void clipLiveAt(tile, clipper, tile.channel.id, plan.offset);
    else void clipVideoAt(tile, clipper, tile.channel.id, plan.video, plan.offset);
  }

  const clipArm = useClipArm(clipHere);

  function momentRows(): MomentRow[] {
    return newest(momentFeed.list).map((m) => {
      const secs = secsOf(m, startedMs);
      return {
        time: secs === null ? '' : clock(secs),
        text: momentText(m),
        goThere: secs !== null && canGoThere(secs, goSource) ? () => rewind.seekTo(secs) : undefined,
        clip: clipFor(secs),
      };
    });
  }

  onDestroy(() => {
    rewind.destroy();
    momentFeed.destroy();
    starts.cancel();
    clearTimeout(retry);
    void stopAds.then((f) => f());
    if (session) void playerIpc.close(session.id);
  });

  const starts = latest();

  /** Only the newest start counts; a failure shows as "didn’t load" (and retries, see above).
   *  `at`: the rewind VOD from there (V1061-03) or the replay (V108-N24), null for live. What
   *  plays keeps playing until the new session is in (Q14 a). */
  async function start(e: Engine, choice: Choice, channel: string, as: string | null, hold = false, at: number | null = null) {
    // The VOD or the replay went away since the seek (or the retry): live instead.
    const mode = at === null ? null : rewind.mode;
    const vod = rewind.vodId;
    if (mode === null || (mode === 'dvr' && !vod)) at = null;
    const current = starts.begin();
    const old = session;
    e.failure = null;
    if (!old) e.waiting = true;
    try {
      // V108-N24 The replay is the live session's own: nothing new opens, nothing closes.
      if (at !== null && mode === 'replay') {
        const origin = rewind.origin;
        const r = liveId ? await playerIpc.replay(liveId, origin + at * 1000, choice === 'audio') : null;
        if (!current()) return;
        if (r) {
          session = r.session;
          ad = 'none';
          await e.start(r.session, choice, r.offset, hold, false, { origin, at });
          if (old && old.id !== r.session.id) void playerIpc.close(old.id);
          return;
        }
        // V108-F47 The replay keeps each track on its own: audio only has nothing from before
        // it was picked, so it goes live and says so (S4-02).
        if (choice === 'audio') toast.info('Audio only starts at live.');
        at = null;
      }
      const s = at === null ? await playerIpc.live(channel, as, replayKey) : await playerIpc.vod(vod!, as);
      if (!current()) return void playerIpc.close(s.id);
      session = s;
      liveId = at === null ? s.id : null;
      ad = 'none';
      await e.start(s, choice, at ?? -1, hold, at !== null);
      if (old && old.id !== s.id) void playerIpc.close(old.id);
    } catch {
      if (!current()) return;
      // A swap that failed leaves the old source playing.
      if (old && session === old && !e.paused) e.note = 'That didn’t load.';
      else e.failure = 'network';
    }
  }

  function reload(visible = false) {
    tries = 0;
    offlineMisses = 0;
    // V110-N8 F5 / Ctrl+R: the spinner shows at once, not after the quiet 300 ms, so it reads as a reload.
    if (engine && visible) {
      engine.waiting = true;
      slow = true;
    }
    if (engine) void start(engine, engine.choice, login, account);
  }
  // V110-N7 F5 / Ctrl+R reload this player like its menu's Reload player.
  // svelte-ignore state_referenced_locally
  const offReload = playerReloads.add({ tile: tile.id, run: () => reload(true) });
  onDestroy(offReload);

  /** The video plays in its own small window (picture in picture). */
  let pip = $state(false);
  $effect(() => (video ? watchPip(video, (on) => (pip = on)) : undefined));

  const controls = {
    // V1061-01 Play goes back to live after a pause (the engine decides).
    // L148 The engine's pause waits while the sound server doesn't answer.
    togglePlay: () => video && (video.paused ? void engine?.resume() : engine ? engine.userPause() : video.pause()),
    toggleMute: () => sound.toggleMute(),
    // P4 Small, a double-click brings the stream back instead.
    toggleFullscreen: () => (mini ? onexpand?.() : shell?.fullscreen()),
    play: () => void engine?.resume(),
    // V1061-03 null: no rewind here, the key stays with the page.
    seekBy: (s: number) => rewind.seekBy(s),
    toLive: () => void rewind.toLive(),
    pause: () => (engine ? engine.pause() : video?.pause()),
    media: () => ({ title: info?.stream?.title || whoName(tile.channel.login, tile.channel.name), artist: whoName(tile.channel.login, tile.channel.name), artwork: info?.avatar }),
  };

  /** V110-U66 Theatre from the player's menu, for a stream in a tab. */
  function theatreHere() {
    const t = mini ? undefined : tabs.tabOf(tile.id);
    return t ? { hint: bindingOf('view.theatre') || undefined, run: () => audioFocus.enterTheatre(t.id, tile.id) } : undefined;
  }

  /** V101-17 */
  function menu() {
    const e = engine;
    return playerEntries({
      kind: 'live',
      // captions-ui
      captions: cc.caps.native || cc.caps.onDevice ? () => cc.open = true : undefined,
      playing: Boolean(e?.playing),
      muted: sound.muted,
      fullscreen: Boolean(document.fullscreenElement),
      keys: playerKeys(),
      quality: e
        ? qualityOptions(e.levels, e.level, e.choice).map((o) => ({ ...o, on: o.choice === e.choice, pick: () => void e.choose(o.choice) }))
        : [],
      togglePlay: controls.togglePlay,
      toggleMute: controls.toggleMute,
      toggleFullscreen: () => {
        if (mini) onexpand?.();
        shell?.fullscreen();
      },
      pip: pipFor(video),
      stats: { on: stats, toggle: () => setStats(!stats) },
      reload: () => reload(),
      moments: mini ? undefined : momentRows(),
      link: `https://www.twitch.tv/${login}`,
      copy: copyText,
      open: openLink,
      // V110-F92 The bar hides these in narrow tiles; same actions (a menu click is the confirm).
      clipLive: onclip || clipOff ? { run: clipHere, busy: clipMaking.busy, off: clipOff ?? (failure ? 'Nothing is playing to clip.' : null) } : undefined,
      popChat: onpopchat,
      theatre: theatreHere(),
    }, login);
  }

  // V101-25 The small stream follows the pointer and lands in the nearest corner, which
  // new ones start in too.
  let box = $state<HTMLElement>();
  /** Picked here, until the setting has it. */
  let placed = $state<Corner | null>(null);
  const corner = $derived(placed ?? settings.v.player.miniCorner ?? 'bottomRight');
  let drag = $state<{ x: number; y: number; dx: number; dy: number; moved: boolean } | null>(null);
  /** The click that ends a drag doesn't pause the stream. */
  let dropped = false;

  function ondown(e: PointerEvent) {
    dropped = false;
    // captions-ui
    if (!mini || !box || e.button !== 0 || (e.target as HTMLElement).closest('button, [data-caption]')) return;
    drag = { x: e.clientX, y: e.clientY, dx: 0, dy: 0, moved: false };
  }

  function onmove(e: PointerEvent) {
    if (!drag || !box?.parentElement) return;
    let dx = e.clientX - drag.x;
    let dy = e.clientY - drag.y;
    if (!drag.moved && Math.hypot(dx, dy) < 5) return;
    // Captured only once it's a drag: a capture from the press would take the double-click
    // that brings the stream back.
    if (!drag.moved) box.setPointerCapture(e.pointerId);
    // Kept inside the stream side.
    const area = box.parentElement.getBoundingClientRect();
    const r = box.getBoundingClientRect();
    const left = r.left - drag.dx;
    const top = r.top - drag.dy;
    dx = Math.min(Math.max(dx, area.left - left), area.right - (left + r.width));
    dy = Math.min(Math.max(dy, area.top - top), area.bottom - (top + r.height));
    drag = { ...drag, dx, dy, moved: true };
  }

  async function onup() {
    const d = drag;
    drag = null;
    if (!d?.moved || !box?.parentElement) return;
    dropped = true;
    const area = box.parentElement.getBoundingClientRect();
    const before = box.getBoundingClientRect();
    const x = before.left + before.width / 2 - area.left < area.width / 2 ? 'Left' : 'Right';
    const next = `${before.top + before.height / 2 - area.top < area.height / 2 ? 'top' : 'bottom'}${x}` as Corner;
    placed = next;
    await tick();
    const after = box.getBoundingClientRect();
    // Reduce motion: it just lands in the corner.
    if (!reduced()) {
      box.animate([{ translate: `${before.left - after.left}px ${before.top - after.top}px` }, { translate: '0 0' }], {
        duration: BASE,
        easing: 'cubic-bezier(0.2, 0.8, 0.2, 1)',
      });
    }
    if (next !== settings.v.player.miniCorner) await settings.patch('player', { miniCorner: next });
    placed = null;
  }

  function onclickcapture(e: MouseEvent) {
    if (!dropped) return;
    dropped = false;
    e.stopPropagation();
  }

  // v1.07 A quiet recheck keeps the offline text up, no spinner in between.
  const failure = $derived(engine?.failure ?? (checking ? 'offline' : quiet ? 'network' : null));
  const key = (id: Parameters<typeof bindingOf>[0], label: string) =>
    bindingOf(id) ? `${label} (${bindingOf(id)})` : label;
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="live {mini ? corner : ''}"
  class:mini
  class:listing
  class:dragging={drag?.moved}
  bind:this={box}
  style:translate={drag?.moved ? `${drag.dx}px ${drag.dy}px` : null}
  onpointerdown={ondown}
  onpointermove={onmove}
  onpointerup={onup}
  onpointercancel={() => (drag = null)}
  {onclickcapture}
>
  <!-- V108-F42 A press on a tile that is hushed only moves the sound here (TileView pick): the tile that has it pauses. -->
  <!-- captions-ui -->
  <Shell bind:this={shell} {controls} {menu} press={!mini && !hushed && !(tile && tabs.soundElsewhere(tile.id))} pinned={!engine?.playing || cc.open || cc.adjusting} onvolume={(s) => sound.step(s)}>
    <!-- V118-23 -->
    {#key `${graphLost.times} ${hung.fresh}`}
      <video
        disableremoteplayback
        bind:this={video}
        playsinline
        data-live-stream
      ></video>
    {/key}
    <!-- captions-ui -->
    <!-- V118-48 Also between two lines: the caption may be on its way to another place. -->
    {#if video && !pip && !failure && !hung.on && (cc.enabled || cc.adjusting)}
      <CaptionOverlay {video} {mini} look={cc.look} text={ccNotice || cc.text} adjusting={cc.adjusting}
        onchange={(v) => cc.change(v)} close={() => cc.adjusting = false} />
    {/if}
    {#if pip}<PipNotice name={whoName(tile.channel.login, tile.channel.name)} avatar={info?.avatar} />{/if}
    {#if engine?.choice === 'audio'}
      <div class="center">
        <Avatar src={info?.avatar} name={tile.channel.name} size={72} />
        <span>Audio only</span>
      </div>
    {/if}
    {#if hung.on && (!failure || failure === 'media' || failure === 'stalled')}
      <!-- V118-75 -->
      <div class="center">
        <span>{HUNG_TEXT}</span>
        <button class="retry" onclick={hung.mute}><Icon name="volumeOff" size={14} />Go on muted</button>
      </div>
    {:else if failure}
      <div class="center">
        <span>
          {failure === 'offline'
            ? `${whoName(tile.channel.login, tile.channel.name)} went offline.`
            : failure === 'geo'
              ? 'Not available in your country.'
              : failure === 'codecs'
                ? CODECS_TEXT
                : failure === 'stalled'
                  ? 'The video stopped.'
                  : 'The stream didn’t load.'}
        </span>
        {#if failure === 'stalled' && engine?.stallReason}
          <!-- L159 Why, in a few words; the details are in logs/player.log. -->
          <span class="why">{engine.stallReason}</span>
        {/if}
        {#if failure !== 'offline' && failure !== 'codecs'}
          <button class="retry" onclick={() => ((tries = 0), engine && void start(engine, engine.choice, login, account))}>
            <Icon name="refresh" size={14} />Try again
          </button>
        {/if}
      </div>
    {:else if ad === 'waiting'}
      <div class="center">
        {#if adLeft !== null}
          <span>Ad break · <span class="adleft">{adClock(adLeft)}</span> left. The stream comes back right after.</span>
        {:else}
          <span>{AD_NOTE}</span>
        {/if}
      </div>
    {:else if engine?.soundHeld}
      <!-- L148 Pause, play, volume and the like wait until the sound server answers. -->
      <div class="center stall"><span class="plate">Sound system isn’t answering</span></div>
    {:else if engine?.holding}
      <!-- V103-07 A click anywhere plays it (Shell). L146 Or it came back from a freeze. -->
      <div class="center held">{frozeHeld ? FREEZE_TEXT : 'Playing elsewhere. Click to play here.'}</div>
    {:else if engine?.stalled}
      <!-- rd-3 On a plate: it reads on bright frames too. -->
      <div class="center stall"><span class="plate">{STALL_TEXT}</span></div>
    {:else if engine?.buffering}
      <!-- V110-F62 Frozen for a few seconds: a quiet note, no button, before the stall note. -->
      <div class="center stall"><span class="plate">{BUFFER_TEXT}</span></div>
    {:else if engine?.waiting && slow}
      <div class="busy"><Loading video size="large" /></div>
    {/if}
    {#if ad === 'backup' || ad === 'showing'}
      <span class="chip">{ad === 'backup' ? 'Skipping an ad break' : 'Ad'}</span>
    {/if}
    {#if !mini}<Celebration login={tile.channel.login} />{/if}
    {#if stats && engine && !pip}
      <Stats read={() => engine!.stats()} {video} onclose={() => setStats(false)} />
    {/if}
    {#if mini}
      <!-- Small, a press drags it; play and pause sit in the middle on hover. -->
      {#if engine && !failure && !hung.on}
        <div class="mini-play">
          <button class="ctl" aria-label={engine.playing ? 'Pause' : 'Play'} onclick={controls.togglePlay}>
            <Icon name={engine.playing ? 'pause' : 'play'} size={26} />
          </button>
        </div>
      {/if}
      <div class="mini-bar">
        <!-- captions-ui -->
        {#if cc.caps.native || cc.caps.onDevice}<CcButton {cc} settings={captionSettings} />{/if}
        <button class="ctl" aria-label="Back to the stream" use:tooltip={'Back to the stream'} onclick={onexpand}>
          <Icon name="expand" size={14} />
        </button>
        <button class="ctl" aria-label="Close" use:tooltip={{ label: 'Close', hint: 'Stops the stream.' }} onclick={onclose}><Icon name="x" size={14} /></button>
      </div>
    {/if}

    {#snippet bar()}
      {#if !mini}
        <!-- V108-P5 A stream that didn't load has nothing to seek in. -->
        {#if rewind.on && !failure}
          <!-- V1061-03 The whole broadcast; at live the thumb sits at the right end. V108-N24 The
               replay: only what it holds, so nothing on the bar moves at live. -->
          <!-- V109-F72 One moment for the whole bar: its end and start read with the play head. -->
          {@const end = rewind.edge}
          {@const b = rewind.start}
          <div class="rows">
            <SeekBar
              duration={end - b}
              time={rewind.pos - b}
              buffered={(rewind.inVod ? (engine?.bufferedEnd ?? 0) : end) - b}
              min={rewind.min - b}
              tone="neutral"
              marks={barMarks}
              format={(t) => (end - b - t < DVR_GAP ? 'Live' : behindText(end - b - t))}
              valueText={rewind.atLive ? 'Live' : `${behindText(rewind.behind ?? 0)} behind live`}
              onseek={(t) => rewind.seekTo(t + b)}
            />
            <div class="row">{@render row()}</div>
          </div>
        {:else}
          {@render row()}
        {/if}
      {/if}
    {/snippet}
  </Shell>
</div>

{#snippet row()}
  <button class="ctl" aria-label={engine?.playing ? 'Pause' : 'Play'} use:tooltip={key('player.playPause', engine?.playing ? 'Pause' : 'Play')} onclick={controls.togglePlay}>
    <Icon name={engine?.playing ? 'pause' : 'play'} size={18} />
  </button>
  <LiveButton behind={rewind.behind} atLive={rewind.atLive} stalled={!!engine?.stalled} ad={ad === 'waiting'} ended={rewind.over || failure === 'offline'} failed={!!failure} hint={bindingOf('player.live')} gain={rewind.inVod ? 0 : (engine?.gain ?? 0)} onlive={() => void rewind.toLive()} />
  <LatencyStat on={!!engine && rewind.atLive && !failure} read={() => engine?.stats().latency ?? null} />
  <Volume volume={sound.volume} muted={sound.muted} boost={sound.boost} onchange={sound.set} onboost={sound.setBoost} />
  <span class="grow"></span>
  {#if onclip}
    <!-- V108-F58 C7 Nothing plays after a failed load: nothing to clip (aria-disabled keeps the tip). -->
    <button class="ctl sec-clip" class:off={!!failure} class:armed={clipArm.armed} class:making={clipMaking.busy} disabled={clipMaking.busy} aria-label="Clip" aria-disabled={failure ? 'true' : undefined} aria-expanded={clipArm.armed} use:tooltip={{ label: 'Clip', hint: failure ? 'Nothing is playing to clip.' : rewind.inVod ? 'Clips the seconds up to here.' : 'Clips the last seconds of the stream.' }} onclick={(e) => !failure && clipArm.click(e)}>
      <Icon name="scissors" size={17} />
    </button>
    {#if clipArm.armed && clipArm.anchor}
      <ConfirmCallout anchor={clipArm.anchor} pressX={clipArm.pressX} label="Click to clip" onconfirm={clipArm.confirm} ondismiss={clipArm.disarm} />
    {/if}
  {:else if clipOff}
    <button class="ctl sec-clip off" aria-label="Clip" aria-disabled={clipFix ? undefined : 'true'} use:tooltip={{ label: 'Clip', hint: clipFix ? `${clipOff} Click to add it.` : clipOff }} onclick={() => clipFix && gate.ask(clipFix.kind, clipFix.account)}>
      <Icon name="scissors" size={17} />
    </button>
  {/if}
  {#if onpopchat}
    <button class="ctl sec-pop" aria-label="Pop out chat" use:tooltip={{ label: 'Pop out chat', hint: 'Chat in its own window, the stream here.' }} onclick={onpopchat}>
      <Icon name="popout" size={16} />
    </button>
  {/if}
  <!-- captions-ui CC shows once this build has a caption source. -->
  {#if cc.caps.native || cc.caps.onDevice}<span class="sec-cc"><CcButton {cc} settings={captionSettings} /></span>{/if}
  {#if engine}<span class="sec-gear"><GearButton {menu} /></span>{/if}
  <button class="ctl" aria-label={playerFullscreen.on ? 'Exit fullscreen' : 'Fullscreen'} use:tooltip={key('player.fullscreen', playerFullscreen.on ? 'Exit fullscreen' : 'Fullscreen')} onclick={controls.toggleFullscreen}>
    <Icon name="expand" size={16} />
  </button>
{/snippet}

<style>
  /* V102-08 */
  .ctl.off {
    opacity: 0.4;
    cursor: default;
  }
  .live {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
  }
  .mini {
    position: absolute;
    z-index: var(--z-panel);
    width: min(320px, 45%);
    aspect-ratio: 16 / 9;
    flex: none;
    border-radius: var(--r-inner-3);
    box-shadow: var(--shadow-pop);
    overflow: hidden;
    touch-action: none;
  }
  .topLeft {
    top: 12px;
    left: 12px;
  }
  .topRight {
    top: 12px;
    right: 12px;
  }
  .bottomLeft {
    bottom: 12px;
    left: 12px;
  }
  .bottomRight {
    bottom: 12px;
    right: 12px;
  }
  .listing.topLeft,
  .listing.topRight {
    top: 68px;
  }
  .dragging {
    cursor: grabbing;
    box-shadow: var(--shadow-dialog);
  }
  .dragging :global(.shell) {
    cursor: grabbing;
  }
  .center {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
    padding: 16px;
    text-align: center;
    color: var(--on-video-dim);
    background: var(--scrim);
  }
  .adleft {
    font-family: var(--font-mono);
    font-variant-numeric: tabular-nums;
  }
  .why {
    max-width: 46ch;
    font-size: 0.8rem;
  }
  .center.held {
    font-size: 0.85rem;
    pointer-events: none;
  }
  /* rd-3 The picture shows through; the text sits on its own plate. */
  .center.stall {
    background: none;
    pointer-events: none;
  }
  .plate {
    padding: 6px 12px;
    background: var(--scrim-strong);
    border-radius: var(--r-surface);
    color: var(--on-video);
  }
  .retry {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 12px;
    background: color-mix(in srgb, var(--on-video) 14%, transparent);
    border: 0;
    border-radius: var(--r-control);
    color: var(--on-video);
  }
  .busy {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    pointer-events: none;
  }
  .chip {
    position: absolute;
    top: 10px;
    right: 10px;
    z-index: 3;
    padding: 3px 8px;
    background: var(--scrim-strong);
    border-radius: var(--r-inner-3);
    font-size: 0.75rem;
    pointer-events: none;
  }
  .rows {
    flex: 1;
    display: flex;
    flex-direction: column;
    /* V108-C33 A little air between the seek bar and the buttons. */
    gap: 4px;
    padding: 0 4px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 2px;
  }
  .grow {
    flex: 1;
  }
  /* V110-F90 The row gives up buttons by the bar's width so nothing leaves a 240 px tile: clip first, then pop out chat. Play, Live, volume and fullscreen stay. */
  @container bar (max-width: 299px) {
    .ctl.sec-clip {
      display: none;
    }
  }
  @container bar (max-width: 269px) {
    .ctl.sec-pop {
      display: none;
    }
  }
  /* captions-ui With CC in the row (46 px) the same order starts earlier, then the gear goes
     (right-click keeps its rows). A build without captions keeps the widths above. */
  .sec-gear, .sec-cc { display: contents; }
  @container bar (max-width: 347px) {
    .ctl.sec-clip:has(~ .sec-cc) { display: none; }
  }
  @container bar (max-width: 317px) {
    .ctl.sec-pop:has(~ .sec-cc) { display: none; }
  }
  @container bar (max-width: 255px) {
    .sec-cc ~ .sec-gear { display: none; }
  }
  .mini-play {
    position: absolute;
    inset: 0;
    z-index: 2;
    display: grid;
    place-items: center;
    background: var(--scrim);
    opacity: 0;
    transition: opacity var(--base) var(--ease);
    pointer-events: none;
  }
  .mini:hover:not(.dragging) .mini-play,
  .mini-play:focus-within {
    opacity: 1;
  }
  .mini:hover:not(.dragging) .mini-play .ctl {
    pointer-events: auto;
  }
  .mini-play .ctl {
    width: 48px;
    height: 48px;
    pointer-events: none;
  }
  .mini-bar {
    position: absolute;
    top: 4px;
    right: 4px;
    z-index: 3;
    display: flex;
    gap: 2px;
    background: var(--scrim);
    border-radius: var(--r-hair-3);
  }
</style>
