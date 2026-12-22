// V116-22 Discord status follows a stream switch within seconds. The effect in
// discordActivity.svelte.ts reports every change at once; this is the safety net for a change it
// missed (a tile state that isn't reactive): once a minute the main window reads what plays
// again and reports it. Rust sends nothing to Discord when that is what it already told it, so
// the minute costs no Discord traffic. The timer lives here, UI side, because only the window
// knows what plays; it runs only while sharing is on, and not while the page is hidden.

import type { OnAir } from '../../ipc/bindings/OnAir';

export const RECHECK_MS = 60_000;

/** Reads and reports what plays every `ms` (`every` is `everyShown`). Returns the stop. */
export function startRecheck(
  read: () => OnAir | null,
  send: (onAir: OnAir | null) => void,
  ms: number,
  every: (f: () => void, ms: number) => () => void,
): () => void {
  return every(() => send(read()), ms);
}
