<!-- A VOD (1.1). Resumes where it was left (P5), previews along the timeline (P6), and
     tells its tile where it is so the chat can replay (P8). V107-Mv Small in a corner while
     the channel's About or Clips shows, paused while a clip plays. -->
<script lang="ts">
  import { onDestroy, untrack } from 'svelte';

  import ConfirmCallout from '../../components/ConfirmCallout.svelte';
  import Icon from '../../components/Icon.svelte';
  import { tooltip } from '../../components/tooltip.svelte';
  import { useClipArm } from './clipArm.svelte';
  import type { Chapter } from '../../ipc/bindings/Chapter';
  import type { MutedPart } from '../../ipc/bindings/MutedPart';
  import type { PlayerSession } from '../../ipc/bindings/PlayerSession';
  import type { Storyboard } from '../../ipc/bindings/Storyboard';
  import type { Tile } from '../../ipc/bindings/Tile';
  import type { Video } from '../../ipc/bindings/Video';
  import { playerIpc } from '../../ipc/player';
  import { accounts } from '../../lib/accounts.svelte';
  import { formatDate } from '../../lib/format';
  import { bindingOf } from '../../lib/hotkeys.svelte';
  import { latest } from '../../lib/latest';
  import { settings } from '../../lib/settings.svelte';
  import { clipMaking, clipVideoAt } from './clipMake.svelte';
  import { Engine } from './engine.svelte';
  import { CODECS_TEXT } from './stall';
  import { playerEntries } from './entries';
  import { playerFullscreen, type TileState } from './players.svelte';
  import { qualityOptions } from './quality';
  import SeekBar from './SeekBar.svelte';
  import GearButton from './GearButton.svelte';
  import Shell from './Shell.svelte';
  import { graphLost } from './graphLost.svelte';
  import { HUNG_TEXT } from './hungOutput';
  import { useHungOutput } from './hungOutput.svelte';
  import { useSound } from './sound.svelte';
  import Stats from './Stats.svelte';
  import { rememberStats, statsWanted } from './statsPref';
  import { clock, linkTime } from './time';
  import { again, type Was } from './again';
  import type { Choice } from './quality';
  import { type Seen, startOf } from './vodStart';
  import { chapterRows } from './chapters';
  import { ownVideo, vodClipOffset } from './vodClip';
  import { watchPip, copyText, openLink, pipFor, playerKeys } from './tools';
  import Volume from './Volume.svelte';
  import Loading from '../../components/Loading.svelte';
  import { layer } from '../../lib/escape';
  import PipNotice from './PipNotice.svelte';
  import { playerReloads } from '../tabs/reload';
  import { tabs } from '../tabs/tabs.svelte';
  import { trackPlayer } from '../stats/watch.svelte';
  import { whoName } from '../../lib/who.svelte';

  interface Props {
    id: string;
    /** Seconds to start at; 0 resumes where it was left. */
    at: number;
    tile: Tile | undefined;
    account: string | null;
    shared?: TileState;
    hushed?: boolean;
    onclose?: () => void;
    /** V107-Mv Small in a corner, over another page. */
    mini?: boolean;
    /** V107-Mv Paused for a clip in front. */
    held?: boolean;
    /** Over a listing page: a top corner sits below its filter bar. */
    listing?: boolean;
    /** V107-Mv Back to full size. */
    onexpand?: () => void;
  }

  let { id, at, tile, account, shared, hushed = false, onclose, mini = false, held = false, listing = false, onexpand }: Props = $props();

  // V108-N14 Escape closes it through the layer stack, so the key is used up here and theatre
  // behind it stays. Not in fullscreen (that leaves first) or from a text field.
  $effect(() => {
    if (!onclose && !mini) return;
    return layer('popover', () => {
      const typing = (document.activeElement as HTMLElement | null)?.closest?.('input, textarea, select, [contenteditable]');
      if (!document.fullscreenElement && !typing) onclose?.();
    });
  });


  let video = $state<HTMLVideoElement>();
  let shell = $state<Shell>();
  let engine = $state<Engine>();
  let session: PlayerSession | null = null;
  let info = $state<Video | null>(null);
  let board = $state<Storyboard | null>(null);
  // V114-25
  let chapters = $state<Chapter[]>([]);
  // V117-06
  let muted = $state<MutedPart[]>([]);
  let time = $state(0);
  let duration = $state(0);
  let buffered = $state(0);
  let speed = $state(1);
  // V110-U64 Remembered per tile.
  let stats = $state(false);
  const setStats = (on: boolean) => {
    stats = on;
    if (tile) rememberStats(tile.id, on);
  };
  $effect(() => {
    stats = tile ? statsWanted(tile.id) : false;
  });
  let saved = 0;
  /** V118-76 */
  let seen: Seen | null = null;
  /** V118-105 */
  let was: Was<Choice> | null = null;
  /** V107-Mv The engine is going: its reset to 0 must not overwrite the saved spot. */
  let gone = false;

  // svelte-ignore state_referenced_locally
  const sound = useSound(() => tile, () => hushed, true);
  const hung = useHungOutput(() => video, sound);

  $effect(() => {
    if (!video) return;
    const [v, vod, from0, who] = [video, id, at, account];
    // V119-04 Only these four start it again. On Linux the engine also reads and marks the sound
    // gate on its way, which opened every recording twice.
    return untrack(() => {
      gone = false;
      const e = new Engine(v, false, false);
      engine = e;
      info = null;
      chapters = [];
      muted = [];
      if (session) void playerIpc.close(session.id);
      session = null;
      const current = starts.begin();
      const from = startOf(seen, vod, from0);
      const key = `${vod} ${who}`;
      const old = again(was, key);
      void (async () => {
        try {
          const [s, last, meta] = await Promise.all([
            playerIpc.vod(vod, who),
            from !== null ? Promise.resolve(from) : playerIpc.position(vod).catch(() => null),
            playerIpc.video(vod).catch(() => null),
          ]);
          // Another video, or this one closed, while the session was made.
          if (!current()) return void playerIpc.close(s.id);
          session = s;
          info = meta;
          // V114-25 V117-06 After the video starts loading; a failure just leaves the bar plain.
          void playerIpc
            .marks(vod)
            .then((m) => {
              if (!current()) return;
              chapters = m.chapters;
              muted = m.muted;
            })
            .catch(() => {});
          // v1.07 No saved spot: the start. -1 put a VOD still recording at its live end.
          await e.start(s, old?.choice ?? settings.v.player.quality, last ?? 0);
        } catch {
          if (current()) e.failure = 'media';
        }
      })();
      const ro = new ResizeObserver(([entry]) => e.fit(entry.contentRect.height * devicePixelRatio));
      ro.observe(v);
      return () => {
        ro.disconnect();
        starts.cancel();
        save();
        gone = true;
        // Not from an engine that never started: it knows nothing of the choice yet.
        if (e.started) was = { key, choice: e.choice, paused: e.leftPaused };
        e.destroy();
      };
    });
  });

  $effect(() => {
    if (video) sound.apply(video);
  });
  // V119-07 A hung sound output holds the clock: loading again wouldn't help.
  $effect(() => {
    if (engine) engine.outputHangs = hung.on;
  });

  // V115-ST3 Watch stats: nothing runs while they're off.
  trackPlayer(() => {
    const v = video;
    const m = info;
    if (!v || !m) return null;
    // V115-ST10 The owner's id once the backend sends it; else the tab's channel when it is the owner.
    const owner = m.channelId || (tile?.channel.login === m.channelLogin ? tile.channel.id : null);
    return {
      video: v,
      kind: 'vod',
      channel: { id: owner, login: m.channelLogin, name: m.channelName },
      category: m.game,
      vodId: id,
      vod: { kind: m.kind, publishedAt: m.publishedAt, lengthS: m.length, title: m.title },
      position: () => v.currentTime,
    };
  });

  $effect(() => {
    if (held) video?.pause();
  });
  $effect(() => video && sound.attach(video));

  $effect(() => {
    // The default too: a reload (quality, audio only, V101-17) would reset it.
    if (video) video.playbackRate = video.defaultPlaybackRate = speed;
  });

  onDestroy(() => {
    starts.cancel();
    save();
    if (shared?.vod?.id === id) shared.vod = null;
    if (session) void playerIpc.close(session.id);
  });

  function ontimeupdate() {
    if (!video || gone) return;
    time = video.currentTime;
    // 0: a new element, or one that was just reset.
    if (time > 0) seen = { id, at, time };
    duration = Number.isFinite(video.duration) ? video.duration : info?.length ?? 0;
    const b = video.buffered;
    buffered = b.length ? b.end(b.length - 1) : 0;
    if (shared) shared.vod = { id, time };
    if (Math.abs(time - saved) > 15) save();
  }

  /** P5 */
  function save() {
    // readyState 0: the element was just reset (a reload, a quality change); its 0 s isn't a spot.
    if (!video || !duration || gone || video.readyState === 0) return;
    saved = video.currentTime;
    void playerIpc.savePosition(id, saved, duration);
  }

  function seek(t: number) {
    if (video) video.currentTime = Math.max(0, duration ? Math.min(t, duration) : t);
  }

  const starts = latest();

  /** V108-N01 The account that may clip this video: the tab's own channel's video, with an
   *  account that can clip. Elsewhere (the stream manager, another channel's video) no clip. */
  const clipper = $derived(
    account && tile && ownVideo(info?.channelLogin, tile.channel.login) && accounts.can('clips', account) && accounts.hasGql(account) ? account : null,
  );

  /** V108-N01 A click: the video up to the play head, as the clip button does for the stream. */
  function clipHere() {
    if (!clipper || !tile) return;
    void clipVideoAt(tile, clipper, tile.channel.id, id, vodClipOffset(video?.currentTime ?? 0, duration));
  }

  const clipArm = useClipArm(clipHere);

  /** A fresh session, carrying on where it was. */
  async function reload() {
    const e = engine;
    if (!e || !video) return;
    const at = video.currentTime;
    const current = starts.begin();
    if (session) void playerIpc.close(session.id);
    session = null;
    e.failure = null;
    e.waiting = true;
    try {
      const s = await playerIpc.vod(id, account);
      if (!current() || engine !== e) return void playerIpc.close(s.id);
      session = s;
      await e.start(s, e.choice, at);
    } catch {
      if (current()) e.failure = 'media';
    }
  }

  // V110-N7 F5 / Ctrl+R reload this player like its menu's Reload player.
  // svelte-ignore state_referenced_locally
  const offReload = playerReloads.add({ tile: tile?.id, run: () => void reload() });
  onDestroy(offReload);

  /** The video plays in its own small window (picture in picture). */
  let pip = $state(false);
  $effect(() => (video ? watchPip(video, (on) => (pip = on)) : undefined));

  const controls = {
    togglePlay: () => video && (video.paused ? void video.play().catch(() => {}) : video.pause()),
    toggleMute: () => sound.toggleMute(),
    // Small, a double-click brings it back instead.
    toggleFullscreen: () => (mini ? onexpand?.() : shell?.fullscreen()),
    play: () => void video?.play().catch(() => {}),
    pause: () => video?.pause(),
    seekBy: (s: number) => video && seek(video.currentTime + s),
    media: () => ({ title: info?.title || 'Video', artist: info?.channelName ? whoName(info.channelLogin, info.channelName) : tile ? whoName(tile.channel.login, tile.channel.name) : '', artwork: info?.thumbnail }),
  };

  /** V101-17 */
  function menu() {
    const e = engine;
    const link = `https://www.twitch.tv/videos/${id}`;
    return playerEntries({
      kind: 'vod',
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
      speed: { now: speed, set: (s) => (speed = s) },
      chapters: chapters.length ? chapterRows(chapters, video?.currentTime ?? 0, seek) : undefined,
      pip: pipFor(video),
      stats: { on: stats, toggle: () => setStats(!stats) },
      reload: () => void reload(),
      clipHere: clipper ? { run: clipHere, busy: clipMaking.busy } : undefined,
      link,
      linkAt: `${link}?t=${linkTime(video?.currentTime ?? 0)}`,
      copy: copyText,
      open: openLink,
    });
  }

  const failure = $derived(engine?.failure);
  const corner = $derived(settings.v.player.miniCorner ?? 'bottomRight');
  const key = (k: Parameters<typeof bindingOf>[0], label: string) => (bindingOf(k) ? `${label} (${bindingOf(k)})` : label);
</script>


<div class="vod {mini ? corner : ''}" class:mini class:held class:listing>
  <!-- V108-F42 As in LivePlayer: a hushed tile's press only moves the sound. -->
  <Shell bind:this={shell} {controls} {menu} press={!hushed && !(tile && tabs.soundElsewhere(tile.id))} pinned={!engine?.playing && !mini} onvolume={(s) => sound.step(s)}>
    <!-- V118-23 -->
    {#key `${graphLost.times} ${hung.fresh}`}
      <video
        disableremoteplayback
        bind:this={video}
        playsinline
        {ontimeupdate}
        ondurationchange={ontimeupdate}
        onpause={save}
        onended={save}
      ></video>
    {/key}
    {#if pip}<PipNotice name={info?.channelName ? whoName(info.channelLogin, info.channelName) : tile ? whoName(tile.channel.login, tile.channel.name) : 'The video'} avatar={null} />{/if}
    {#if hung.on && (!failure || failure === 'media')}
      <!-- V118-75 -->
      <div class="center">
        <span>{HUNG_TEXT}</span>
        <button class="retry" onclick={hung.mute}><Icon name="volumeOff" size={14} />Go on muted</button>
      </div>
    {:else if failure}
      <div class="center">
        {failure === 'subs'
          ? 'This video is for subscribers only.'
          : failure === 'gone'
            ? 'This video is gone.'
            : failure === 'geo'
              ? 'Not available in your country.'
              : failure === 'codecs'
                ? CODECS_TEXT
                : 'The video didn’t load.'}
        {#if failure !== 'subs' && failure !== 'gone' && failure !== 'geo' && failure !== 'codecs'}
          <button class="retry" onclick={() => void reload()}><Icon name="refresh" size={14} />Try again</button>
        {/if}
      </div>
    {:else if engine?.waiting}
      <div class="busy"><Loading video size="large" /></div>
    {/if}
    {#if stats && engine}<Stats read={() => engine!.stats()} {video} onclose={() => setStats(false)} />{/if}
    {#if mini}
      {#if engine && !failure && !hung.on}
        <div class="mini-play">
          <button class="ctl" aria-label={engine.playing ? 'Pause' : 'Play'} onclick={controls.togglePlay}>
            <Icon name={engine.playing ? 'pause' : 'play'} size={26} />
          </button>
        </div>
      {/if}
      <div class="mini-bar">
        <button class="ctl" aria-label="Back to the video" use:tooltip={'Back to the video'} onclick={onexpand}><Icon name="expand" size={14} /></button>
        <button class="ctl" aria-label="Close" use:tooltip={'Close the video'} onclick={onclose}><Icon name="x" size={14} /></button>
      </div>
    {/if}

    {#snippet top()}
      {#if !mini}
        <div class="title">
          <b>{info?.title || 'Video'}</b>
          {#if info}<span>{[info.game, formatDate(new Date(info.publishedAt))].filter(Boolean).join(' · ')}</span>{/if}
        </div>
        {#if onclose}
          <button class="ctl" aria-label="Close" use:tooltip={'Close the video'} onclick={onclose}><Icon name="x" size={16} /></button>
        {/if}
      {/if}
    {/snippet}

    {#snippet bar()}
      {#if !mini}
        <div class="rows">
          <SeekBar {duration} {time} {buffered} {chapters} {muted} startedAt={info?.kind === 'archive' ? info.publishedAt : null} storyboard={board} onwantpreview={() => void playerIpc.storyboard(id).then((b) => (board = b)).catch(() => {})} onseek={seek} />
          <div class="row">
            <button class="ctl" aria-label={engine?.playing ? 'Pause' : 'Play'} use:tooltip={key('player.playPause', engine?.playing ? 'Pause' : 'Play')} onclick={controls.togglePlay}>
              <Icon name={engine?.playing ? 'pause' : 'play'} size={18} />
            </button>
            <Volume volume={sound.volume} muted={sound.muted} boost={sound.boost} onchange={sound.set} onboost={sound.setBoost} />
            <span class="clock">{clock(time)} / {clock(duration)}</span>
            <span class="grow"></span>
            {#if clipper}
              <button class="ctl" class:armed={clipArm.armed} class:making={clipMaking.busy} aria-label="Clip" aria-expanded={clipArm.armed} use:tooltip={{ label: 'Clip', hint: 'Clips the seconds before this point.' }} disabled={clipMaking.busy} onclick={clipArm.click}>
                <Icon name="scissors" size={17} />
              </button>
              {#if clipArm.armed && clipArm.anchor}
                <ConfirmCallout anchor={clipArm.anchor} pressX={clipArm.pressX} label="Click to clip" onconfirm={clipArm.confirm} ondismiss={clipArm.disarm} />
              {/if}
            {/if}
            {#if engine}<GearButton {menu} />{/if}
            <button class="ctl" aria-label={playerFullscreen.on ? 'Exit fullscreen' : 'Fullscreen'} use:tooltip={key('player.fullscreen', playerFullscreen.on ? 'Exit fullscreen' : 'Fullscreen')} onclick={controls.toggleFullscreen}>
              <Icon name="expand" size={16} />
            </button>
          </div>
        </div>
      {/if}
    {/snippet}
  </Shell>
</div>

<style>
  .vod {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
  }
  /* V107-Mv Like the small stream (P4), in the same corner. */
  .mini {
    position: absolute;
    z-index: var(--z-panel);
    width: min(320px, 45%);
    aspect-ratio: 16 / 9;
    flex: none;
    border-radius: var(--r-inner-3);
    box-shadow: var(--shadow-pop);
    overflow: hidden;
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
  /* Over a clip: smaller, clear of its title and controls. */
  .held {
    width: min(220px, 35%);
  }
  .listing.topLeft,
  .listing.topRight {
    top: 68px;
  }
  .held.topLeft,
  .held.topRight {
    top: 52px;
  }
  .held.bottomLeft,
  .held.bottomRight {
    bottom: 64px;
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
  .mini:hover .mini-play,
  .mini-play:focus-within {
    opacity: 1;
  }
  .mini:hover .mini-play .ctl {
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
  .center {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    padding: 16px;
    text-align: center;
    color: var(--on-video-dim);
    background: var(--scrim);
  }
  .retry {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 10px;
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
  .title {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .title b,
  .title span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .title span {
    font-size: 0.8rem;
    opacity: 0.85;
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
  .clock {
    margin-left: 4px;
    font-size: 0.8rem;
    font-variant-numeric: tabular-nums;
  }
  .grow {
    flex: 1;
  }
</style>
