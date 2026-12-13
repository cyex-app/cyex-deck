// V115-H1 How tall a card is, as a rank for the windowed grid: more lines rank higher, and each
// rank is one height. Pure. Mirrors the cards' markup: change both together.

import type { ChannelCard } from '../../ipc/bindings/ChannelCard';

/** StreamCard: +1 with the category line, +2 with the tag chips (taller than a line). */
export function streamRank(c: ChannelCard, { game = true, tags = true } = {}): number {
  const s = c.stream;
  if (!s) return 0;
  return (game && s.game ? 1 : 0) + (tags && s.tags.length ? 2 : 0);
}

/** ChannelTile: +1 with the last category or title, +2 with the next planned stream. */
export function tileRank(c: ChannelCard, next: string): number {
  return (c.lastGame || c.lastTitle ? 1 : 0) + (next ? 2 : 0);
}
