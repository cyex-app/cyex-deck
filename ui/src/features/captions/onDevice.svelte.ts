// Captions pass 2: the real CaptionFeed. On-device recognition in the caption worker (Rust:
// app/src/captions), fed by a tap on the player's audio (tap.ts). English only for now.
//
// Nothing runs until a tile switches CC on: the one capability read is a file check in Rust,
// made the first time a player asks (no worker, no model, no listener, no timer).

import { captionsIpc, type CaptionMsg } from '../../ipc/captions';
import type { CaptionCapabilities, CaptionFeed } from './contract';
import { tap } from './tap';
import { frame } from './wire';

/** Test hook (pass-2 test plan E3, C10): set from CDP to see messages and frames with the
 *  player's time. Unset, it costs one property read. Never gets audio. */
type Probe = (m: CaptionMsg | { kind: 'frame'; samples: number; start: number }, now: number) => void;
const probe = () => (globalThis as { __captionProbe?: Probe }).__captionProbe;

/** Frames waiting for the one in flight (1.2 s). */
const MAX_QUEUED = 8;

let found = $state<{ onDevice: boolean; languages: string[] } | null>(null);
let asked = false;

function ask(): void {
  if (asked) return;
  asked = true;
  captionsIpc.available().then(
    (a) => (found = a),
    () => (found = { onDevice: false, languages: [] }),
  );
}

export function onDeviceFeed(media: () => HTMLVideoElement | undefined): CaptionFeed {
  return {
    capabilities(): CaptionCapabilities {
      ask();
      return { native: false, onDevice: !!found?.onDevice, languages: found?.languages ?? [], translateToEnglish: false };
    },
    open(tile, request, sink) {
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
        .open(tile, (m) => {
          if (stopped) return;
          probe()?.(m, video.currentTime);
          if (m.kind === 'event') sink.event(m.event);
          else sink.status(m.status);
        })
        .then(
          (id) => {
            if (!id) return;
            if (stopped) return void captionsIpc.close(id).catch(() => {});
            session = id;
            stopTap = tap(
              video,
              (pcm, start, generation) => {
                if (queue.length >= MAX_QUEUED) queue.shift();
                queue.push(frame({ session: id, generation, sequence: sequence++, start }, pcm));
                if (!sending) pump();
                probe()?.({ kind: 'frame', samples: pcm.length, start }, video.currentTime);
              },
              () => !stopped && sink.status({ state: 'unavailable', reason: 'noAudio' }),
            ).stop;
          },
          () => !stopped && sink.status({ state: 'unavailable', reason: 'failed' }),
        );
      return () => {
        stopped = true;
        stopTap?.();
        if (session) void captionsIpc.close(session).catch(() => {});
      };
    },
  };
}
