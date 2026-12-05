// V113-06 The last stream of a channel, fetched when its name is first hovered and shared by
// the stream header and the chat header. One fetch per login, kept a few minutes.

import type { LastStream } from '../../ipc/bindings/LastStream';
import { channelIpc } from '../../ipc/player';

const TTL_MS = 5 * 60_000;

interface Entry {
  at: number;
  /** undefined: on its way; null: never streamed or unknown. */
  last: LastStream | null | undefined;
}

const entries = $state<Record<string, Entry>>({});

/** Hover: starts the fetch when there's none or it's old. Call from an event, not a derived. */
export function loadLastStream(login: string): void {
  const key = login.toLowerCase();
  const e = entries[key];
  const age = e ? Date.now() - e.at : Infinity;
  // On its way (undefined) is retried after 15 s; known stays TTL_MS.
  if (e && age < (e.last === undefined ? 15_000 : TTL_MS)) return;
  const keep = e?.last;
  entries[key] = { at: Date.now(), last: keep };
  channelIpc
    .about(key)
    .then((a) => (entries[key] = { at: Date.now(), last: a?.lastStream ?? null }))
    .catch(() => (entries[key] = { at: Date.now(), last: keep }));
}

/** What's known (reactive), without fetching: undefined until the first answer. */
export function knownLastStream(login: string): LastStream | null | undefined {
  return entries[login.toLowerCase()]?.last;
}
