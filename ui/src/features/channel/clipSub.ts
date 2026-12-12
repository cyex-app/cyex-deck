// V114-24 The line under a clip card: the channel (when many channels share the list), who
// clipped it, and the date.

import type { Clip } from '../../ipc/bindings/Clip';

export function clipSub(c: Pick<Clip, 'channelName' | 'clippedBy'>, date: string, showChannel: boolean): string {
  return [showChannel && c.channelName, c.clippedBy && `by ${c.clippedBy}`, date].filter(Boolean).join(' · ');
}
