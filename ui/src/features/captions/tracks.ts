// Captions pass 8: which sound track of a player's capture to listen to.
//
// When a player gets a new source (rewind, back to live, a stream that was opened again), its
// capture gets a new track and keeps the old one, which still says "live" but stays silent. The
// newest is the one that sounds.

export function pickTrack<T extends { readyState: string }>(all: readonly T[]): { use: T | undefined; old: T[] } {
  const live = all.filter((t) => t.readyState === 'live');
  const use = live.at(-1);
  return { use, old: all.filter((t) => t !== use) };
}
