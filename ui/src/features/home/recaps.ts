// V114-26 Which followed channels to ask for a Stream Recap: the ones that streamed in the
// last week (a recap is the last stream's reel), newest first, at most 30. Pure.

import type { ChannelCard } from '../../ipc/bindings/ChannelCard';

const WEEK_MS = 7 * 24 * 3_600_000;
export const RECAP_ASKED = 30;

export function recapCandidates(follows: readonly ChannelCard[], now: number, max = RECAP_ASKED): string[] {
  const at = (c: ChannelCard) => Date.parse(c.stream?.startedAt ?? c.lastLive ?? '') || 0;
  return follows
    .filter((c) => now - at(c) < WEEK_MS && at(c) > 0)
    .sort((a, b) => at(b) - at(a))
    .slice(0, max)
    .map((c) => c.id);
}
