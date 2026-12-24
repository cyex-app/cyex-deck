// V107-M1 History goes on screen a piece per frame: a chat shown again gets its older lines
// back in chunks, and two chunks landing in one frame drew 100 lines at once (a 90 ms frame).
// Queued chunks arrive newest first; each holds its lines oldest first.

export const PIECE = 25;

type Item = { id: string };

/** The newest `n` lines still queued, taken out of the queue. */
export function nextPiece<T extends Item>(queue: T[][], n = PIECE): T[] {
  while (queue.length && !queue[0].length) queue.shift();
  const chunk = queue[0];
  if (!chunk) return [];
  const piece = chunk.splice(Math.max(0, chunk.length - n));
  if (!chunk.length) queue.shift();
  return piece;
}

/** V118-85 `list` without lines whose id is in `known` already, repeats inside `list` included:
 *  one repeated id breaks the keyed list and takes the whole tab down. The new ids are added. */
export function eachOnce<T extends Item>(list: readonly T[], known: Set<string>): T[] {
  return list.filter((m) => !known.has(m.id) && known.add(m.id));
}

/** `piece` above `list`, without lines it has already. V114 `known`: the ids of `list`, kept by
 *  the room (the new ones are added), so a piece doesn't build a Set of every line. */
export function prepend<T extends Item>(list: T[], piece: T[], known: Set<string> = new Set(list.map((m) => m.id))): T[] {
  const fresh = eachOnce(piece, known);
  return fresh.length ? [...fresh, ...list] : list;
}
