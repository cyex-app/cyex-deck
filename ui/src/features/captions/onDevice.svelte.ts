// Captions pass 2: the real CaptionFeed. On-device recognition in the caption worker (Rust:
// app/src/captions), fed by a tap on the player's audio (tap.ts). Pass 4: English, Spanish and
// French (whichever packs are installed); Rust picks the language and the model.
//
// Nothing runs until a tile switches CC on: the one capability read is a file check in Rust,
// made the first time a player asks (no worker, no model, no listener, no timer).

import { captionsIpc, type CaptionAvailable, type CaptionMsg } from '../../ipc/captions';
import type { CaptionCapabilities, CaptionFeed, CaptionStatus } from './contract';
import { onModels } from './models.svelte';
import { SilenceWatch } from './silence';
import { platform } from '../../lib/platform';
import { graphLost } from '../player/graphLost.svelte';
import { tapAac } from './aacTap';
import { AGAIN, listen, outputRuns } from './output';
import { tap } from './tap';
import { frame, frameAac } from './wire';

/** Test hook (pass-2 test plan E3, C10): set from CDP to see messages and frames with the
 *  player's time. Unset, it costs one property read. Never gets audio. */
type Probe = (m: CaptionMsg | { kind: 'frame'; samples: number; start: number; generation: number; pcm: Int16Array }, now: number) => void;
const probe = () => (globalThis as { __captionProbe?: Probe }).__captionProbe;

/** One look at the sound output for all tiles that ask at the same time. */
let looking: Promise<boolean> | undefined;
const runs = () => (looking ??= outputRuns().finally(() => (looking = undefined)));

/** Frames waiting for the one in flight (1.2 s). */
const MAX_QUEUED = 8;

let found = $state<CaptionAvailable | null>(null);
let asked = false;

function look(): void {
  captionsIpc.available().then(
    (a) => (found = a),
    () => (found = { onDevice: false, languages: [], accurate: false, accurateBytes: 0, translate: [] }),
  );
}

function ask(): void {
  if (asked) return;
  asked = true;
  look();
  // Pass 7: again when a model came or went.
  onModels(look);
}

/** Pass 4: there is a high-accuracy model, here or to download (the setting is offered only then). */
export function accurateOffered(): boolean {
  ask();
  return !!found?.accurate;
}

/** Bytes it still has to download. */
export function accurateMissing(): number {
  ask();
  return found?.accurateBytes ?? 0;
}

export const accurateInstalled = (): boolean => accurateOffered() && !accurateMissing();

type Open = CaptionFeed['open'];

export function onDeviceFeed(media: () => HTMLVideoElement | undefined): CaptionFeed {
  return {
    capabilities(tile: string): CaptionCapabilities {
      // V118-35 The mod view's own player is in no tab, so there is nowhere to keep its captions: no CC.
      if (tile.startsWith('modview-stream/')) return { languages: [], native: false, onDevice: false, translateToEnglish: false };
      ask();
      return { native: false, onDevice: !!found?.onDevice, languages: found?.languages ?? [], translateToEnglish: !!found?.translate.length };
    },
    // Pass 7: without its model a tile waits, stopped, and starts by itself once one came.
    open(tile, request, sink) {
      let stop = () => {};
      let off: (() => void) | undefined;
      const begin = () => {
        off?.();
        off = undefined;
        stop = attach(media, tile, request, {
          event: sink.event,
          status(s) {
            sink.status(s);
            if (s.state !== 'unavailable' || s.reason !== 'needsDownload') return;
            off ??= onModels(begin);
            // Not inside `attach`, which may still be on its way.
            queueMicrotask(() => off && stop());
          },
        });
      };
      begin();
      return () => {
        off?.();
        off = undefined;
        stop();
      };
    },
  };
}

function attach(media: () => HTMLVideoElement | undefined, tile: Parameters<Open>[0], request: Parameters<Open>[1], sink: Parameters<Open>[2]): () => void {
  const video = media();
  // No stream captions yet; a language without a model says so.
  if (!video || request.source === 'stream') {
    sink.status({ state: 'unavailable', reason: 'failed' });
    return () => {};
  }
  if (request.spoken !== 'auto' && !(found?.languages ?? []).includes(request.spoken)) {
    sink.status({ state: 'unavailable', reason: 'unsupportedLanguage' });
    return () => {};
  }
  let stopped = false;
  let session = 0;
  let sequence = 0;
  let stopTap: (() => void) | undefined;
  // Pass 4: "no audio" only for a broken capture (silence.ts); Rust's own status otherwise.
  let last: CaptionStatus = { state: 'starting' };
  let noAudio = false;
  const quiet = (v: boolean) => {
    if (v === noAudio) return;
    noAudio = v;
    sink.status(v ? { state: 'unavailable', reason: 'noAudio' } : last);
  };
  let ears: ReturnType<typeof listen> | undefined;
  /** V118-66 The PC's sound output hangs. */
  let deaf = false;
  const watch = new SilenceWatch((v) => {
    if (!deaf) quiet(v);
  });
  const now = () => performance.now() / 1000;
  const played = () => watch.tick(now(), !video.paused);
  const held = () => watch.tick(now(), false);
  video.addEventListener('timeupdate', played);
  video.addEventListener('pause', held);
  video.addEventListener('playing', held);
  // Pass 4 (spec 21): an unseen tile (held tab, 0 px, hidden window) gets no events; Rust
  // keeps the newest and sends it when the tile shows again.
  let shown = true;
  const look = () => {
    const v = video.clientWidth > 0 && video.clientHeight > 0 && !document.hidden;
    if (v === shown || !session) return;
    shown = v;
    void captionsIpc.visible(session, v).catch(() => {});
  };
  const sizes = new ResizeObserver(look);
  sizes.observe(video);
  document.addEventListener('visibilitychange', look);
  // One frame in flight at a time: async commands may run out of order in Rust. A backlog
  // past MAX_QUEUED (Rust busy or gone) drops the oldest; the gap shows in the sequence.
  const queue: Uint8Array[] = [];
  let sending = false;
  const pump = () => {
    const body = queue.shift();
    if (!body || stopped) return void (sending = false);
    sending = true;
    captionsIpc.audio(body).then(pump, pump);
  };
  captionsIpc
    .open(tile, request.spoken, request.show === 'en', (m) => {
      if (stopped) return;
      probe()?.(m, video.currentTime);
      if (m.kind === 'event') return sink.event(m.event);
      last = m.status;
      if (!noAudio) sink.status(m.status);
    })
    .then(
      (id) => {
        if (!id) return;
        if (stopped) return void captionsIpc.close(id).catch(() => {});
        session = id;
        shown = true;
        look();
        const push = (body: Uint8Array) => {
          if (queue.length >= MAX_QUEUED) queue.shift();
          queue.push(body);
          if (!sending) pump();
        };
        // WebKitGTK doesn't give the player's sound (docs/captions/linux.md): the stream's own goes out.
        if (platform.os === 'linux') {
          stopTap = tapAac(video, (adts, start, generation) => {
            watch.heard(now());
            push(frameAac({ session: id, generation, sequence: sequence++, start }, adts));
            probe()?.({ kind: 'frame', samples: 0, start, generation, pcm: new Int16Array(0) }, video.currentTime);
          }).stop;
          return;
        }
        const capture = () => tap(
          video,
          (pcm, start, generation) => {
            ears?.heard(watch.frame(pcm, now()), pcm.length / 16_000);
            push(frame({ session: id, generation, sequence: sequence++, start }, pcm));
            probe()?.({ kind: 'frame', samples: pcm.length, start, generation, pcm }, video.currentTime);
          },
          () => !stopped && sink.status({ state: 'unavailable', reason: 'noAudio' }),
        ).stop;
        ears = listen({
          // A picked device is a player's own (output.svelte.ts); only the default one can be looked at.
          runs: () => (video.sinkId ? Promise.resolve(true) : runs()),
          capture,
          deaf(v) {
            deaf = v;
            quiet(v);
          },
          // Every player of the window hangs on that output: they start over with new video elements.
          hung: () => void graphLost.times++,
          later(fn) {
            const timer = setTimeout(fn, AGAIN);
            return () => clearTimeout(timer);
          },
        });
        stopTap = ears.stop;
      },
      () => !stopped && sink.status({ state: 'unavailable', reason: 'failed' }),
    );
  return () => {
    stopped = true;
    video.removeEventListener('timeupdate', played);
    video.removeEventListener('pause', held);
    video.removeEventListener('playing', held);
    sizes.disconnect();
    document.removeEventListener('visibilitychange', look);
    stopTap?.();
    if (session) void captionsIpc.close(session).catch(() => {});
  };
}
