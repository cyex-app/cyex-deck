<!-- A clip (1.19, 1.20): a plain MP4 from Twitch's CDN, in the quality that fits the
     player unless one is picked (V101-17). A clip that was just made (P9) may need a few
     seconds before it plays. -->
<script module lang="ts">
  import { systemIpc } from '../../ipc/system';
  import { scanGate } from './mediaScan';

  // V118-86 Linux: a clip or story can be the page's first video, so it waits for the plugin scan too.
  const pluginScan = scanGate(() => systemIpc.mediaReady());
</script>

<script lang="ts">
  import { onDestroy, untrack } from 'svelte';

  import Icon from '../../components/Icon.svelte';
  import { tooltip } from '../../components/tooltip.svelte';
  import type { ClipPlayback } from '../../ipc/bindings/ClipPlayback';
  import type { Tile } from '../../ipc/bindings/Tile';
  import { playerIpc } from '../../ipc/player';
  import { bindingOf } from '../../lib/hotkeys.svelte';
  import { clipSaves } from './clipSave.svelte';
  import { afterAsk, type Answer, ASK_MS } from './clipWait';
  import { isFresh } from './freshClips';
  import { HUNG_TEXT } from './hungOutput';
  import { useHungOutput } from './hungOutput.svelte';
  import { playerEntries } from './entries';
  import { playerFullscreen } from './players.svelte';
  import SeekBar from './SeekBar.svelte';
  import Shell from './Shell.svelte';
  import { useSound } from './sound.svelte';
  import { clock } from './time';
  import { copyText, openLink, playerKeys } from './tools';
  import Volume from './Volume.svelte';
  import { errorText } from '../../lib/errors';
  import { layer } from '../../lib/escape';
  import { releaseMedia } from '../../lib/releaseMedia';
  import { formatDate } from '../../lib/format';
  import { trackPlayer } from '../stats/watch.svelte';
  import { whoName } from '../../lib/who.svelte';

  interface Props {
    slug: string;
    tile: Tile | undefined;
    /** Once its details are in, for the frame around it. */
    onloaded?: (clip: ClipPlayback) => void;
    /** V102-08 Made just now: Twitch needs a few seconds before it plays. */
    fresh?: boolean;
    /** V103-14 Over the stream (1.20): fullscreen is the clip alone. */
    alone?: boolean;
    /** Shows a header with the clip's title and a Close button. */
    onclose?: () => void;
  }

  let { slug, tile, onloaded, fresh = false, alone = false, onclose }: Props = $props();

  // V108-N14 Escape closes it through the layer stack, so the key is used up here and theatre
  // behind it stays. Not in fullscreen (that leaves first) or from a text field.
  $effect(() => {
    if (!onclose) return;
    return layer('popover', () => {
      const typing = (document.activeElement as HTMLElement | null)?.closest?.('input, textarea, select, [contenteditable]');
      if (!document.fullscreenElement && !typing) onclose?.();
    });
  });


  let video = $state<HTMLVideoElement>();
  let shell = $state<Shell>();
  let clip = $state<ClipPlayback | null>(null);
  let problem = $state<string | null>(null);
  let playing = $state(false);
  let time = $state(0);
  let duration = $state(0);
  let buffered = $state(0);
  let height = $state(720);
  /** A file picked from the menu, by its place in the list (landscape, then portrait, P11);
   * `null` fits the player with a landscape file. */
  let picked = $state<number | null>(null);
  let waitTimer: ReturnType<typeof setTimeout> | undefined;
  /** V102-08 The file failed and is being asked for again. */
  let retrying = $state(false);
  let fileTries = 0;

  // svelte-ignore state_referenced_locally
  const sound = useSound(() => tile);
  // V118-89 A hanging sound output holds a clip at its place too (V118-75).
  const hung = useHungOutput(() => video, sound);

  // svelte-ignore state_referenced_locally
  void load(slug, 0);

  // V115-ST3 Watch stats: nothing runs while they're off.
  trackPlayer(() => {
    const v = video;
    const c = clip?.clip;
    if (!v || !c) return null;
    return {
      video: v,
      kind: 'clip',
      channel: { id: tile?.channel.login === c.channelLogin ? tile.channel.id : null, login: c.channelLogin, name: c.channelName },
      category: c.game,
      clip: { slug: c.slug, title: c.title, lengthS: c.duration },
      position: () => v.currentTime,
    };
  });
  let gone = false;
  onDestroy(() => {
    gone = true;
    clearTimeout(waitTimer);
  });

  /** A fresh clip isn't there right away: ask again while Twitch makes it (V109-F73, clipWait.ts). */
  async function load(s: string, tries: number) {
    const made = fresh || isFresh(s);
    let answer: Answer;
    let failure: unknown = null;
    try {
      const c = await playerIpc.clip(s);
      if (gone) return;
      if (c.state === 'ready') {
        await pluginScan.wait();
        if (gone) return;
        problem = null;
        clip = c.clip;
        onloaded?.(c.clip);
        return;
      }
      answer = c.state;
    } catch (e) {
      if (gone) return;
      // V102-08 A clip just made can answer oddly until Twitch is done with it.
      answer = 'error';
      failure = e;
    }
    const next = afterAsk(answer, tries + 1, made);
    problem = next.text ?? errorText(failure);
    if (next.retry) waitTimer = setTimeout(() => void load(s, tries + 1), ASK_MS);
  }

  /** V102-08 Twitch lists a new clip's files a moment before its servers have them, and a
   * video that failed doesn't ask again on its own. */
  function onerror() {
    if (!video || fileTries >= 10) {
      retrying = false;
      return;
    }
    fileTries++;
    retrying = true;
    clearTimeout(waitTimer);
    waitTimer = setTimeout(() => video?.load(), 2000);
  }

  /** The picked file, else the smallest one at least as tall as the player. */
  const all = $derived([...(clip?.qualities ?? []), ...(clip?.portrait ?? [])]);
  const file = $derived.by(() => {
    const q = clip?.qualities ?? [];
    if (picked !== null && all[picked]) return all[picked];
    const fits = q.filter((x) => x.height >= height);
    return fits.length ? fits[fits.length - 1] : q[0];
  });
  const src = $derived(file?.url);

  /** V108-N02 Saves the file the player plays; a portrait cut saves the best landscape one. */
  function saveClip() {
    const landscape = clip?.qualities.find((q) => q === file);
    void clipSaves.save(slug, landscape?.height ?? null);
  }
  const saving = $derived(clipSaves.has(slug));
  /** v1.07 Where the old file was, and whether it was paused, when another file takes over
   *  (a resize, the quality menu). The new source resets the time to 0 before it loads, and
   *  autoplay started a paused clip over from the top. */
  let carry: { t: number; paused: boolean } | null = null;
  $effect.pre(() => {
    void src;
    void hung.fresh;
    const v = untrack(() => video);
    // V110-F69 Paused only if it had played: a file swapped before autoplay started (the resize
    // that follows the first layout) is not "paused by the user"; a carried pause (kicked) stays.
    if (v?.currentSrc) carry = { t: v.currentTime, paused: v.paused && (v.played.length > 0 || kicked === v.currentSrc) };
  });

  function onloadedmetadata() {
    const c = carry;
    carry = null;
    if (!video || !c) return;
    video.currentTime = c.t;
    // Before autoplay kicks in: it stays paused.
    if (c.paused) {
      video.pause();
      kicked = video.currentSrc;
    }
  }
  /** V110-F61 The first canplay of each file starts it when the attribute alone didn't (a clip
   *  opened from the Clips page sat paused at 0:00). A paused carry-over stays paused. */
  let kicked = '';
  function oncanplay() {
    retrying = false;
    if (!video || kicked === video.currentSrc) return;
    kicked = video.currentSrc;
    if (!video.paused || video.ended) return;
    const file = kicked;
    // V118-107 Refused: not the user's pause, so the next canplay (or another file) tries again.
    // An AbortError is a pause or a new file that came in between.
    video.play().catch((e: unknown) => {
      const why = e instanceof Error ? e.name : 'unknown';
      if (kicked !== file || !video?.paused || why === 'AbortError') return;
      kicked = '';
      void playerIpc.log(`clip: play refused: ${why}`).catch(() => {});
    });
  }
  const name = (q: { height: number; frameRate: number }) => `${q.height}p${q.frameRate > 31 ? Math.round(q.frameRate) : ''}`;

  $effect(() => {
    if (video) sound.apply(video);
  });
  $effect(() => video && sound.attach(video));

  $effect(() => {
    if (!video) return;
    // V103-03 Out of sight (0 px) keeps the file: another one would load again on return.
    const ro = new ResizeObserver(([e]) => {
      if (e.contentRect.height > 0) height = e.contentRect.height * devicePixelRatio;
    });
    ro.observe(video);
    return () => ro.disconnect();
  });

  function ontimeupdate() {
    if (!video) return;
    time = video.currentTime;
    duration = Number.isFinite(video.duration) ? video.duration : 0;
    const b = video.buffered;
    buffered = b.length ? b.end(b.length - 1) : 0;
  }

  const controls = {
    togglePlay: () => video && (video.paused ? void video.play().catch(() => {}) : video.pause()),
    toggleMute: () => sound.toggleMute(),
    toggleFullscreen: () => shell?.fullscreen(),
    play: () => void video?.play().catch(() => {}),
    pause: () => video?.pause(),
    seekBy: (s: number) => video && (video.currentTime = Math.min(Math.max(0, video.currentTime + s), duration || Infinity)),
    media: () =>
      clip && { title: clip.clip.title || 'Clip', artist: whoName(clip.clip.channelLogin, clip.clip.channelName), artwork: clip.clip.thumbnail },
  };

  /** V101-17 */
  function menu() {
    const landscape = clip?.qualities.length ?? 0;
    return playerEntries({
      kind: 'clip',
      playing,
      muted: sound.muted,
      fullscreen: Boolean(document.fullscreenElement),
      keys: playerKeys(),
      quality: [
        { label: 'Auto', hint: picked === null && file ? name(file) : undefined, on: picked === null, pick: () => (picked = null) },
        ...all.map((q, i) => ({
          label: i < landscape ? name(q) : `Portrait ${name(q)}`,
          on: picked === i,
          pick: () => (picked = i),
        })),
      ],
      togglePlay: controls.togglePlay,
      toggleMute: controls.toggleMute,
      toggleFullscreen: controls.toggleFullscreen,
      save: clip ? { saving: saving ? clipSaves.text(slug) : null, start: saveClip, stop: () => clipSaves.cancel(slug) } : undefined,
      link: `https://clips.twitch.tv/${slug}`,
      copy: copyText,
      open: openLink,
    });
  }
  const key = (k: Parameters<typeof bindingOf>[0], label: string) => (bindingOf(k) ? `${label} (${bindingOf(k)})` : label);
</script>


{#snippet head()}
  <div class="title">
    <b>{clip?.clip.title || 'Clip'}</b>
    {#if clip}
      <span>
        {[clip.clip.clippedBy && `Clipped by ${clip.clip.clippedBy}`, formatDate(new Date(clip.clip.createdAt))].filter(Boolean).join(' · ')}
      </span>
    {/if}
  </div>
  <button class="ctl" aria-label="Close" use:tooltip={'Close'} onclick={onclose}><Icon name="x" size={16} /></button>
{/snippet}

<Shell bind:this={shell} {controls} {menu} {alone} pinned={!playing} onvolume={(s) => sound.step(s)} top={onclose ? head : undefined}>
  {#if src}
    <!-- The clip's place in the stream keeps going when the quality changes. Twitch clips
         have no captions. -->
    <!-- svelte-ignore a11y_media_has_caption -->
    {#key hung.fresh}
      <video
        disableremoteplayback
        bind:this={video}
        use:releaseMedia
        {src}
        autoplay
        playsinline
        onplay={() => {
          playing = true;
          if (video) kicked = video.currentSrc;
        }}
        onpause={() => (playing = false)}
        {onloadedmetadata}
        {oncanplay}
        {onerror}
        {ontimeupdate}
      ></video>
    {/key}
    {#if hung.on}
      <div class="center hung">
        <span>{HUNG_TEXT}</span>
        <button class="retry" onclick={hung.mute}><Icon name="volumeOff" size={14} />Go on muted</button>
      </div>
    {:else if retrying}<div class="center over">Getting the clip ready…</div>{/if}
  {:else}
    <div class="center">{problem ?? ''}</div>
  {/if}

  {#snippet bar()}
    <div class="rows">
      <SeekBar {duration} {time} {buffered} onseek={(t) => video && (video.currentTime = t)} />
      <div class="row">
        <button class="ctl" aria-label={playing ? 'Pause' : 'Play'} use:tooltip={key('player.playPause', playing ? 'Pause' : 'Play')} onclick={controls.togglePlay}>
          <Icon name={playing ? 'pause' : 'play'} size={18} />
        </button>
        <Volume volume={sound.volume} muted={sound.muted} onchange={sound.set} />
        <span class="clock">{clock(time)} / {clock(duration)}</span>
        <span class="grow"></span>
        {#if clip}
          {#if saving}
            <span class="clock">{clipSaves.text(slug)}</span>
            <button class="ctl" aria-label="Stop saving" use:tooltip={'Stop saving'} onclick={() => clipSaves.cancel(slug)}><Icon name="x" size={16} /></button>
          {:else}
            <button class="ctl" aria-label="Save as MP4" use:tooltip={{ label: 'Save as MP4', hint: 'Saves this clip as a video file.' }} onclick={saveClip}>
              <Icon name="download" size={16} />
            </button>
          {/if}
        {/if}
        <button class="ctl" aria-label={playerFullscreen.on ? 'Exit fullscreen' : 'Fullscreen'} use:tooltip={key('player.fullscreen', playerFullscreen.on ? 'Exit fullscreen' : 'Fullscreen')} onclick={controls.toggleFullscreen}>
          <Icon name="expand" size={16} />
        </button>
      </div>
    </div>
  {/snippet}
</Shell>

<style>
  .center.over {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }
  .center {
    flex: 1;
    display: grid;
    place-items: center;
    padding: 16px;
    color: var(--on-video-dim);
    text-align: center;
  }
  .center.hung {
    position: absolute;
    inset: 0;
    align-content: center;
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
