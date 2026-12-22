// Captions pass 2: the caption coordinator in Rust (app/src/captions).

import { Channel, invoke } from '@tauri-apps/api/core';

import type { CaptionEvent, CaptionStatus } from '../features/captions/contract';

export type CaptionMsg = { kind: 'event'; event: CaptionEvent } | { kind: 'status'; status: CaptionStatus };

export interface CaptionAvailable {
  onDevice: boolean;
  languages: string[];
  /** Pass 4: the high-accuracy model is installed. */
  accurate: boolean;
  /** Pass 6: languages that can be shown in English. */
  translate: string[];
}

export const captionsIpc = {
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
