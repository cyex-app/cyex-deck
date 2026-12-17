// Captions pass 2: the caption coordinator in Rust (app/src/captions).

import { Channel, invoke } from '@tauri-apps/api/core';

import type { CaptionEvent, CaptionStatus } from '../features/captions/contract';

export type CaptionMsg = { kind: 'event'; event: CaptionEvent } | { kind: 'status'; status: CaptionStatus };

export interface CaptionAvailable {
  onDevice: boolean;
  languages: string[];
}

export const captionsIpc = {
  /** Whether this build can make captions. Looks for files only. */
  available: () => invoke<CaptionAvailable>('caption_available'),
  /** CC on for a tile in this window. Resolves to the session id; 0 = none (the reason
   *  arrives on the channel). */
  open: (tile: string, onMessage: (m: CaptionMsg) => void) => {
    const onEvent = new Channel<CaptionMsg>();
    onEvent.onmessage = onMessage;
    return invoke<number>('caption_open', { tile, onEvent });
  },
  close: (session: number) => invoke<void>('caption_close', { session }),
  /** One tap frame (`wire.ts`). */
  audio: (body: Uint8Array) => invoke<void>('caption_audio', body),
};
