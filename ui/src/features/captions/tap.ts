// Captions pass 2: the capture tap (strategy A2, decided by test: tests/captions/pass2-test-plan.md C1-C10).
//
// `video.captureStream()` gives the element's decoded audio before its volume and mute, so a
// muted tile still captions, and the element itself is never touched: no change to its
// volume, mute, output device, boost graph or A/V delay, so nothing can become audible and
// avsync never reloads. The stream feeds a worklet in a context of its own that has no
// output device (`sinkId: none`): it never plays anything.
//
// One context for every tap in the window, made by the first tap and closed with the last.

import workletUrl from './tap.worklet.ts?worker&url';
import type { TapFrame, TapOptions } from './tap.worklet';
import { frameStart, isCatchUp, type Place } from './seek.ts';
import { pickTrack } from './tracks.ts';

/** 150 ms frames at 16 kHz. */
const FRAME = 2_400;
const POOL = 8;

let ctx: AudioContext | null = null;
let loaded: Promise<AudioContext> | null = null;
let taps = 0;

function context(): Promise<AudioContext> {
  if (!loaded) {
    let c: AudioContext;
    try {
      // No device: the context renders but plays nowhere.
      c = new AudioContext({ sinkId: { type: 'none' } } as AudioContextOptions);
    } catch {
      return Promise.reject(new Error('no audio context'));
    }
    ctx = c;
    loaded = c.audioWorklet.addModule(workletUrl).then(() => c);
  }
  return loaded;
}

function release(): void {
  if (--taps > 0 || !ctx) return;
  const c = ctx;
  ctx = null;
  loaded = null;
  void c.close().catch(() => {});
}

export interface Tap {
  stop(): void;
}

/** Calls `frame` with each 150 ms of the video's sound (16 kHz mono PCM16) while it plays.
 *  `start` is the media time of the frame's first sample; `generation` goes up on a seek or a
 *  new source. `frame` must use `pcm` before it returns (the buffer goes back to the pool). */
export function tap(
  video: HTMLVideoElement,
  frame: (pcm: Int16Array, start: number, generation: number) => void,
  failed: () => void,
): Tap {
  taps++;
  let stopped = false;
  let generation = 1;
  let node: AudioWorkletNode | undefined;
  let source: MediaStreamAudioSourceNode | undefined;
  let stream: MediaStream | undefined;
  /** Where the play head was at the last frame (pass 4: catch-up seeks keep the generation). */
  let place: Place | null = null;
  const bump = () => void generation++;
  const seeking = () => {
    if (!isCatchUp(place, video.currentTime, performance.now() / 1000)) bump();
    place = null;
  };
  video.addEventListener('seeking', seeking);
  video.addEventListener('emptied', bump);

  /** Video tracks of the capture cost a copy of every picture: never keep one. Nor an old sound track. */
  const tracks = () => {
    if (!stream || !node || stopped) return;
    for (const t of stream.getVideoTracks()) {
      t.stop();
      stream.removeTrack(t);
    }
    const { use: audio, old } = pickTrack(stream.getAudioTracks());
    for (const t of old) {
      t.stop();
      stream.removeTrack(t);
    }
    if (source && audio && source.mediaStream.getAudioTracks()[0] === audio) return;
    source?.disconnect();
    source = undefined;
    if (!audio || !ctx) return;
    source = ctx.createMediaStreamSource(new MediaStream([audio]));
    source.connect(node);
    bump();
  };

  context().then(
    (c) => {
      if (stopped) return;
      const options: TapOptions = { frame: FRAME, pool: POOL };
      node = new AudioWorkletNode(c, 'cyex-caption-tap', { numberOfInputs: 1, numberOfOutputs: 0, processorOptions: options });
      const port = node.port;
      port.onmessage = (e: MessageEvent<TapFrame>) => {
        const f = e.data;
        const pcm = new Int16Array(f.pcm);
        if (!stopped && !video.paused) {
          // The frame ended `c.currentTime - f.end` ago on the context's clock; the sound runs
          // at the playback rate (low-latency steering, VOD speed).
          const rate = video.playbackRate || 1;
          const start = frameStart(video.currentTime, c.currentTime, f.end, pcm.length, rate);
          place = { time: video.currentTime, at: performance.now() / 1000, rate };
          frame(pcm, start, generation);
        }
        if (!stopped) port.postMessage(f.pcm, [f.pcm]);
      };
      // Not in lib.dom's HTMLVideoElement; Chromium has it.
      const s = (video as HTMLVideoElement & { captureStream(): MediaStream }).captureStream();
      stream = s;
      s.addEventListener('addtrack', tracks);
      s.addEventListener('removetrack', tracks);
      tracks();
      if (c.state !== 'running') void c.resume().catch(() => {});
    },
    () => {
      if (!stopped) failed();
    },
  );

  return {
    stop() {
      if (stopped) return;
      stopped = true;
      video.removeEventListener('seeking', seeking);
      video.removeEventListener('emptied', bump);
      stream?.removeEventListener('addtrack', tracks);
      stream?.removeEventListener('removetrack', tracks);
      source?.disconnect();
      if (node) {
        node.port.onmessage = null;
        // Not closed: a closed port could drop the stop before the worklet reads it.
        node.port.postMessage('stop');
      }
      for (const t of stream?.getTracks() ?? []) t.stop();
      release();
    },
  };
}
