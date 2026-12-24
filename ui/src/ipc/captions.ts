// Captions pass 2: the caption coordinator in Rust (app/src/captions).

import { Channel, invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

import type { CaptionEvent, CaptionStatus } from '../features/captions/contract';

export type CaptionMsg = { kind: 'event'; event: CaptionEvent } | { kind: 'status'; status: CaptionStatus };

export interface CaptionAvailable {
  onDevice: boolean;
  languages: string[];
  /** Pass 4: there is a high-accuracy model. */
  accurate: boolean;
  /** Pass 7: bytes it still has to download, 0 once it is here. */
  accurateBytes: number;
  /** Pass 6: languages that can be shown in English. */
  translate: string[];
}

/** Pass 7: captions as a tile wants them. */
export interface CaptionWish {
  tile: string;
  spoken: string;
  english: boolean;
}

export type CaptionOffer =
  | { state: 'ready' }
  | { state: 'unsupported' }
  /** There is a model but no host to get it from. */
  | { state: 'notYet'; spoken: string }
  | {
      state: 'download';
      /** Its download in `CaptionDownloads`. */
      key: string;
      spoken: string;
      /** The speech model is missing; false: only the translation. */
      speech: boolean;
      english: boolean;
      accurate: boolean;
      bytes: number;
      /** Less than `bytes` after a stopped download. */
      left: number;
    };

export type CaptionProblem = { kind: 'offline' | 'gone' | 'wrong' | 'disk' } | { kind: 'space'; need: number; free: number };

export type CaptionJob = {
  key: string;
  spoken: string;
  accurate: boolean;
  english: boolean;
  total: number;
  done: number;
} & ({ state: 'waiting' | 'running' | 'retrying' } | { state: 'failed'; problem: CaptionProblem });

export interface CaptionDownloads {
  /** Goes up when a model came or went. */
  models: number;
  jobs: CaptionJob[];
}

export interface CaptionModel {
  id: string;
  languages: string[];
  accurate: boolean;
  translation: boolean;
  bytes: number;
  inUse: boolean;
}

export interface CaptionModels {
  list: CaptionModel[];
  /** Files all models share. */
  shared: number;
  canDownload: boolean;
  canRemove: boolean;
  /** Ids of all models this build offers, and `app` where the Visual C++ runtime came with it. */
  offered: string[];
}

export const captionsIpc = {
  /** What a tile still has to download. Looks at the disk only. */
  offer: (wish: CaptionWish) => invoke<CaptionOffer>('caption_offer', { wish }),
  /** Starts it. Nothing else asks the host for anything. */
  download: (wish: CaptionWish) => invoke<void>('caption_download', { wish }),
  cancelDownload: (key: string) => invoke<void>('caption_download_cancel', { key }),
  downloads: () => invoke<CaptionDownloads>('caption_downloads'),
  onDownloads: (f: (d: CaptionDownloads) => void): Promise<UnlistenFn> => listen<CaptionDownloads>('captions:downloads', (e) => f(e.payload)),
  models: () => invoke<CaptionModels>('caption_models'),
  remove: (id: string) => invoke<void>('caption_remove', { id }),
  /** Whether this build can make captions. Looks for files only. */
  available: () => invoke<CaptionAvailable>('caption_available'),
  /** CC on for a tile in this window, in `spoken` (`auto` or a tag). Resolves to the session
   *  id; 0 = none (the reason arrives on the channel). */
  open: (tile: string, spoken: string, english: boolean, onMessage: (m: CaptionMsg) => void) => {
    const onEvent = new Channel<CaptionMsg>();
    onEvent.onmessage = onMessage;
    return invoke<number>('caption_open', { tile, spoken, english, onEvent });
  },
  /** The tile went out of sight or came back (Rust holds its events while hidden). */
  visible: (session: number, visible: boolean) => invoke<void>('caption_visible', { session, visible }),
  close: (session: number) => invoke<void>('caption_close', { session }),
  /** One tap frame (`wire.ts`). */
  audio: (body: Uint8Array) => invoke<void>('caption_audio', body),
};
