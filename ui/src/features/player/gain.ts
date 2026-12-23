// V105-10 The boost's gain, put between a player's video and the speakers the first time
// it's boosted. A media element can't leave its audio graph again, so later it just
// stays at gain 1. Changes glide, so toggling never clicks.
// A limiter after the gain keeps loud parts from clipping (LIMITER in boost.ts).
// K3 Its sound then trails the picture; graphDelay gives by how much (avsync.ts).
// V1051-01 Its own AudioContext (the app's chime plays in Rust now). It plays on the streams'
// device through an audio player of its own (routeOutput).
import { measured } from './avsync';
import { graphGain, LIMITER, LIMITER_MAKEUP, mayBuild, needsResume } from './boost';
import { routeOutput } from './output.svelte';
import { platform } from '../../lib/platform';
import { graphLost } from './graphLost.svelte';
import { soundGate } from './soundGate.svelte';

const gains = new WeakMap<HTMLMediaElement, { node: GainNode; chain: AudioNode[] }>();
/** L146 Boosted players whose graph waits for their first play (V118-23 or for the context to
 *  run), with the gain to set then. */
const unwaited = new Map<HTMLMediaElement, number>();
let looking: ReturnType<typeof setTimeout> | undefined;
const armedPlay = new WeakSet<HTMLMediaElement>();
/** Time constant of a gain change, in seconds. */
const GLIDE = 0.02;

let boostCtx: AudioContext | undefined;
/** Plays the boost graphs' sound on the streams' device. */
let outEl: HTMLAudioElement | undefined;
let outNode: MediaStreamAudioDestinationNode | undefined;

/** V118-23 Linux: the context's output doesn't survive the sound server. After a stall it plays on
 *  once it was suspended and resumed. When the server is gone its clock stands for good, and a
 *  video in it hangs at the next source: the context is closed then, and once the server is back
 *  its players start over with new video elements (graphLost.svelte.ts). */
let died = false;
function watchServer(): void {
  if (platform.os !== 'linux' || watching) return;
  watching = true;
  soundGate.onChange(({ back }) => {
    if (soundGate.gone && boostCtx) {
      void boostCtx.close().catch(() => {});
      boostCtx = undefined;
      died = true;
    }
    if (!back) return;
    if (died) {
      died = false;
      graphLost.times++;
    } else if (boostCtx) {
      const ctx = boostCtx;
      void ctx.suspend().then(() => ctx.resume()).catch(() => {});
    }
    for (const [video, value] of [...unwaited]) put(video, value, true);
  });
}
let watching = false;

/** The window's one boost context, made the first time a player is boosted. */
function boostContext(): AudioContext {
  if (!boostCtx) {
    watchServer();
    const ctx = (boostCtx = new AudioContext());
    // L22 A WebKitGTK build without MediaStream output would go silent here: it plays to the
    // context's own output instead (the streams' device setting then has no say).
    // V118-23 So does every WebKitGTK: a video's sound sent through a MediaStream into an audio player
    // came out silent (2.52.6, GStreamer 1.24 and 1.28). Linux has no device setting.
    if (platform.os !== 'linux' && typeof ctx.createMediaStreamDestination === 'function' && 'srcObject' in HTMLMediaElement.prototype) {
      outNode = ctx.createMediaStreamDestination();
      outEl = new Audio();
      outEl.srcObject = outNode.stream;
      routeOutput(outEl);
    }
    ctx.addEventListener('statechange', () => {
      keepRunning(ctx);
      waited();
    });
    keepRunning(ctx);
  }
  return boostCtx;
}

/** V1051-01 A suspended context freezes the picture of every video routed through it, so resume
 * at once, and on the next click or key too (autoplay rules may refuse the first try). */
function keepRunning(ctx: AudioContext): void {
  if (outEl?.paused) void outEl.play().catch(() => {});
  if (!needsResume(ctx.state)) return;
  void ctx.resume().catch(() => {});
  if (armed) return;
  armed = true;
  const again = () => {
    window.removeEventListener('pointerdown', again, true);
    window.removeEventListener('keydown', again, true);
    armed = false;
    keepRunning(ctx);
  };
  window.addEventListener('pointerdown', again, true);
  window.addEventListener('keydown', again, true);
}

/** One pair of click/key listeners at a time, however often the context stalls. */
let armed = false;

/** Whether `video`'s sound goes through the boost graph (V1051-01: setSinkId on it fails). */
export function inGraph(video: HTMLMediaElement): boolean {
  return gains.has(video);
}

/** K3 Seconds this video's sound trails its picture: 0 unless it's in the boost graph. Null
 *  until the context reads an output latency (0 right after it starts, then the device's). */
export function graphDelay(video: HTMLMediaElement): number | null {
  if (!boostCtx || !gains.has(video)) return 0;
  // L22 No outputLatency (WebKit): no delay to read, so none to wait for.
  if (typeof boostCtx.outputLatency !== 'number') return 0;
  if (!(boostCtx.outputLatency > 0)) return null;
  return measured(boostCtx.baseLatency, boostCtx.outputLatency);
}

/** K3 Sent on the video at each gain change once it's in the graph: its delay may be new. */
export const GRAPH_EVENT = 'cyexgraph';

/** V118-23 Builds the graphs that waited for the context to run. */
function waited(): void {
  clearTimeout(looking);
  if (boostCtx?.state !== 'running') return;
  for (const [video, value] of [...unwaited]) if (!video.paused) put(video, value, true);
}

/** Sets the boost's gain on `video`. Builds the graph only when `build` (the player is boosted).
 *  `heard`: what the element itself is set to, 0 while muted. */
export function setGain(video: HTMLMediaElement, value: number, build: boolean, heard: number): void {
  put(video, graphGain(platform.os === 'linux', value, heard), build);
}

function put(video: HTMLMediaElement, value: number, build: boolean): void {
  let node = gains.get(video)?.node;
  // Players never boosted don't get an AudioContext at all.
  if (!node && !build) return void unwaited.delete(video);
  const linux = platform.os === 'linux';
  // L146 A paused one doesn't start the context either, nor anyone while the server can't take it.
  const context = linux && ((!node && video.paused) || soundGate.blocked || soundGate.gone) ? null : boostContext();
  if (!node && !mayBuild(linux, video.paused, context)) {
    watchServer();
    unwaited.set(video, value);
    if (!armedPlay.has(video)) {
      armedPlay.add(video);
      video.addEventListener('play', () => {
        armedPlay.delete(video);
        const next = unwaited.get(video);
        if (next !== undefined) put(video, next, true);
      }, { once: true });
    }
    if (!context) return;
    keepRunning(context);
    // Running, but its clock hasn't moved yet: looked at again.
    if (context.state === 'running') {
      clearTimeout(looking);
      looking = setTimeout(waited, 100);
    }
    return;
  }
  unwaited.delete(video);
  if (node && !boostCtx) return;
  const ctx = boostContext();
  if (!node) {
    node = ctx.createGain();
    node.gain.value = value;
    const limiter = ctx.createDynamicsCompressor();
    limiter.threshold.value = LIMITER.threshold;
    limiter.knee.value = LIMITER.knee;
    limiter.ratio.value = LIMITER.ratio;
    limiter.attack.value = LIMITER.attack;
    limiter.release.value = LIMITER.release;
    const makeup = ctx.createGain();
    makeup.gain.value = LIMITER_MAKEUP;
    const source = ctx.createMediaElementSource(video);
    source.connect(node).connect(limiter).connect(makeup).connect(outNode ?? ctx.destination);
    gains.set(video, { node, chain: [source, node, limiter, makeup] });
    const wake = () => keepRunning(ctx);
    video.addEventListener('play', wake);
    video.addEventListener('playing', wake);
  }
  keepRunning(ctx);
  node.gain.setTargetAtTime(value, ctx.currentTime, GLIDE);
  video.dispatchEvent(new Event(GRAPH_EVENT));
}

/** Takes a closed player's boost graph out of the context, so channel switches don't pile them up. */
export function releaseGain(video: HTMLMediaElement): void {
  unwaited.delete(video);
  const g = gains.get(video);
  if (!g) return;
  gains.delete(video);
  for (const n of g.chain) n.disconnect();
}
