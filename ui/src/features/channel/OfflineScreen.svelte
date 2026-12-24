<!-- V118-34 An offline channel's own clip or picture from cyex.tv, behind the offline card.
     Decoration, not a player: silent, no controls, never a stream for anything else in the app.
     The card's own view stays until the first frame (or the poster) is ready, and on any failure.
     Out of sight, under a clip or story and in a hidden window there is no video at all. -->
<script module lang="ts">
  import { systemIpc } from '../../ipc/system';
  import { scanGate } from '../player/mediaScan';

  // V118-17 Linux: the page's first video waits for the plugin scan, this one too.
  const pluginScan = scanGate(() => systemIpc.mediaReady());
</script>

<script lang="ts">
  import { untrack } from 'svelte';

  import Icon from '../../components/Icon.svelte';
  import { tooltip } from '../../components/tooltip.svelte';
  import { cyextvIpc, type OfflineFile, type OfflineScreen } from '../../ipc/cyextv';
  import { onShown, pageHidden } from '../../lib/awake';
  import { CYEXTV_READY } from '../../lib/cyextv';
  import { platform } from '../../lib/platform';
  import { releaseMedia } from '../../lib/releaseMedia';
  import { settings } from '../../lib/settings.svelte';
  import { streamer } from '../../lib/streamer.svelte';
  import { soundGate } from '../player/soundGate.svelte';
  import { pickFile, playsSmoothly, showing } from './offlineScreen';

  interface Props {
    channelId: string;
    /** A clip or story plays over it. */
    covered: boolean;
    /** Its picture is up: the card makes room. */
    up?: boolean;
    /** The play button is there. */
    asks?: boolean;
  }

  let { channelId, covered, up = $bindable(false), asks = $bindable(false) }: Props = $props();

  /** No first frame by then: the still. */
  const LOAD_MS = 20_000;
  /** A resize settles this long before a larger file is looked for. */
  const SETTLE_MS = 500;

  let probe = $state<HTMLElement>();
  let screen = $state.raw<OfflineScreen | null>(null);
  let inView = $state(false);
  let hidden = $state(pageHidden());
  let failed = $state(false);
  let pressed = $state(false);
  let posterUp = $state(false);
  /** The file that plays, and for a moment the larger one that takes over from it. */
  let clips = $state.raw<OfflineFile[]>([]);
  /** The file whose picture is up. */
  let drawn = $state<string | null>(null);
  let size = $state.raw({ width: 0, height: 0 });

  const query = matchMedia('(prefers-reduced-motion: reduce)');
  let reduced = $state(query.matches);
  $effect(() => {
    const f = () => (reduced = query.matches);
    query.addEventListener('change', f);
    return () => query.removeEventListener('change', f);
  });
  $effect(() => onShown((h) => (hidden = h)));

  // Someone's own upload, like a profile picture: streamer mode keeps both off a stream.
  const setting = $derived(CYEXTV_READY && !streamer.hides('hideAvatars') ? settings.v.player.offlineScreens : 'off');
  const off = $derived(setting === 'off');
  const seen = $derived(inView && !hidden && !covered);
  const show = $derived(showing(screen, setting, reduced, failed));
  const run = $derived(seen && (show === 'clip' || (show === 'ask' && pressed)));
  const poster = $derived(show === 'still' || show === 'ask' ? (screen?.poster ?? null) : null);

  $effect(() => {
    if (!probe) return;
    const io = new IntersectionObserver((e) => (inView = e[e.length - 1].isIntersecting));
    let timer: ReturnType<typeof setTimeout> | undefined;
    const ro = new ResizeObserver(([e]) => {
      const { width, height } = e.contentRect;
      clearTimeout(timer);
      timer = setTimeout(() => (size = { width, height }), size.width ? SETTLE_MS : 0);
    });
    io.observe(probe);
    ro.observe(probe);
    return () => {
      io.disconnect();
      ro.disconnect();
      clearTimeout(timer);
    };
  });

  // Asked once, the first time the offline channel is really on screen.
  let asked = false;
  let gone = false;
  $effect(() => () => void (gone = true));
  $effect(() => {
    if (off) {
      asked = false;
      screen = null;
      failed = pressed = false;
      return;
    }
    if (!seen || asked) return;
    asked = true;
    cyextvIpc
      .offlineScreen(channelId)
      .then((s) => !gone && asked && (screen = s))
      .catch(() => {});
  });

  $effect(() => {
    if (!run) {
      untrack(() => {
        clips = [];
        drawn = null;
      });
      return;
    }
    const s = screen;
    const box = { width: size.width * devicePixelRatio, height: size.height * devicePixelRatio };
    if (!s || !box.width || !box.height) return;
    let stale = false;
    const pick = async () => {
      await pluginScan.wait();
      return stale ? null : pickFile(s, box, (f) => playsSmoothly(s, f));
    };
    void pick().then((f) => {
      if (stale) return;
      const now = clips[clips.length - 1];
      if (!f) failed = true;
      else if (!now) clips = [f];
      // Only ever a larger one: a smaller player keeps what it has.
      else if (f.height > now.height) clips = [...clips.filter((c) => c.url === drawn), f];
    });
    return () => (stale = true);
  });

  function gaveUp(url: string) {
    // The larger file didn't work: the one that plays stays.
    if (drawn && drawn !== url) clips = clips.filter((c) => c.url !== url);
    else failed = true;
  }

  /** A silent loop of `url`; its picture shows from the first frame on. */
  function clip(v: HTMLVideoElement, url: string) {
    let alive = true;
    const first = () => {
      if (!alive || drawn === url) return;
      clearTimeout(late);
      drawn = url;
      clips = clips.filter((c) => c.url === url);
    };
    const bad = () => alive && gaveUp(url);
    const late = setTimeout(bad, LOAD_MS);
    v.muted = v.defaultMuted = v.playsInline = true;
    // V118-88 WebKitGTK's own loop starts over long before the end from the second pass on.
    if (platform.os !== 'linux') v.loop = true;
    else
      v.addEventListener('ended', () => {
        if (!alive) return;
        v.currentTime = 0;
        void v.play().catch(() => {});
      });
    v.disablePictureInPicture = true;
    v.disableRemotePlayback = true;
    // Linux: it has no sound, so nothing of it waits for a stuck sound server.
    soundGate.empty(v);
    v.addEventListener('error', bad);
    v.requestVideoFrameCallback?.(first);
    // V118-87 WebKitGTK sends no frame callback for a video nobody sees yet, and it stays unseen
    // until then: a clip that moves has its picture as well.
    v.addEventListener('timeupdate', () => v.currentTime > 0 && v.readyState >= 2 && first());
    v.src = url;
    v.play().catch((e: unknown) => (e as Error)?.name === 'NotAllowedError' && bad());
    return {
      destroy() {
        alive = false;
        clearTimeout(late);
      },
    };
  }

  const shown = $derived((poster !== null && posterUp) || drawn !== null);
  const button = $derived(show === 'ask' && posterUp);
  $effect(() => {
    up = shown;
    asks = button;
  });
  $effect(() => () => void (up = asks = false));
  const label = $derived(pressed ? 'Stop the offline screen' : screen?.flashing ? 'Play the offline screen. It flashes.' : 'Play the offline screen');
</script>

<div class="screen" class:up={shown} bind:this={probe} aria-hidden="true">
  {#if poster}
    <img src={poster} alt="" decoding="async" draggable="false" onload={() => (posterUp = true)} onerror={() => (posterUp = false)} />
  {/if}
  {#each clips as c (c.url)}
    <video data-offline-screen class:drawn={drawn === c.url} tabindex="-1" use:clip={c.url} use:releaseMedia></video>
  {/each}
  <!-- The card's row stays readable on any picture. -->
  <span class="shade"></span>
</div>
{#if button}
  <button aria-label={label} use:tooltip={label} onclick={() => (pressed = !pressed)}>
    <Icon name={pressed ? 'pause' : 'play'} size={14} />
  </button>
{/if}

<style>
  .screen {
    position: absolute;
    inset: 0;
    overflow: hidden;
    background: #000;
    opacity: 0;
    pointer-events: none;
  }
  .screen.up {
    opacity: 1;
    transition: opacity var(--base) var(--ease);
  }
  img,
  video {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: contain;
  }
  video:not(.drawn) {
    opacity: 0;
  }
  .shade {
    position: absolute;
    inset: auto 0 0;
    height: 120px;
    /* Dark enough behind the whole row for its text on white (4.5:1), then gone. */
    background: linear-gradient(to top, rgba(0, 0, 0, 0.8), rgba(0, 0, 0, 0.68) 50px, rgba(0, 0, 0, 0.28) 86px, transparent);
  }
  button {
    position: absolute;
    z-index: 1;
    /* In the middle of the card's row. */
    bottom: 18px;
    right: 14px;
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    padding: 0;
    /* As the Hide chat button over a player: seen on any picture and on the black bars. */
    background: color-mix(in srgb, var(--elevated) 80%, transparent);
    border: 1px solid color-mix(in srgb, var(--border-strong) 70%, transparent);
    border-radius: var(--r-control);
    color: var(--text);
  }
  button:hover {
    background: var(--elevated);
  }
  @container (max-height: 124px) {
    button {
      bottom: 14px;
    }
  }
</style>
