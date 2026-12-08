// V105-10 The boost's gain, put between a player's video and the speakers the first time
// it's boosted. A media element can't leave its audio graph again, so later it just
// stays at gain 1. Changes glide, so toggling never clicks.
// A limiter after the gain keeps loud parts from clipping (LIMITER in boost.ts).
// K3 Its sound then trails the picture; graphDelay gives by how much (avsync.ts).
// V1051-01 Its own AudioContext (the app's chime plays in Rust now). It plays on the streams'
// device through an audio player of its own (routeOutput).
import { measured } from './avsync';
import { LIMITER, LIMITER_MAKEUP, needsResume } from './boost';
import { routeOutput } from './output.svelte';
import { platform } from '../../lib/platform';

const gains = new WeakMap<HTMLMediaElement, { node: GainNode; chain: AudioNode[] }>();
/** L146 Boosted players whose graph waits for their first play, with the gain to set then. */
const unwaited = new WeakMap<HTMLMediaElement, number>();
/** Time constant of a gain change, in seconds. */
const GLIDE = 0.02;

let boostCtx: AudioContext | undefined;
/** Plays the boost graphs' sound on the streams' device. */
let outEl: HTMLAudioElement | undefined;
let outNode: MediaStreamAudioDestinationNode | undefined;

/** The window's one boost context, made the first time a player is boosted. */
function boostContext(): AudioContext {
  if (!boostCtx) {
    const ctx = (boostCtx = new AudioContext());
    // L22 A WebKitGTK build without MediaStream output would go silent here: it plays to the
    // context's own output instead (the streams' device setting then has no say).
    if (typeof ctx.createMediaStreamDestination === 'function' && 'srcObject' in HTMLMediaElement.prototype) {
      outNode = ctx.createMediaStreamDestination();
      outEl = new Audio();
      outEl.srcObject = outNode.stream;
      routeOutput(outEl);
    }
    ctx.addEventListener('statechange', () => keepRunning(ctx));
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

/** Sets the boost's gain on `video`. Builds the graph only when `build` (the player is boosted). */
export function setGain(video: HTMLMediaElement, value: number, build: boolean): void {
  let node = gains.get(video)?.node;
  // Players never boosted don't get an AudioContext at all.
  if (!node && !build) return void unwaited.delete(video);
  // L146 Linux: a paused player's graph waits for its first play. Starting the context waits on
  // the sound server, so a held player (after a freeze, L146) must not build it before that.
  if (!node && platform.os === 'linux' && video.paused) {
    if (!unwaited.has(video)) video.addEventListener('play', () => unwaited.has(video) && setGain(video, unwaited.get(video)!, true), { once: true });
    unwaited.set(video, value);
    return;
  }
  unwaited.delete(video);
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
  const g = gains.get(video);
  if (!g) return;
  gains.delete(video);
  for (const n of g.chain) n.disconnect();
}
