// L148 The sound server's state as the pages see it, and what a player owes once it's back.
// Pure parts of soundGate.svelte.ts and the engine's hold (tested).

/** L165 'full': it stopped accepting and its backlog is full, so a connect fails at once.
 *  L167 Also a server that takes connections and doesn't answer, once Rust cut the web
 *  processes' link to it: a new sink fails at once the same way. */
export type ServerState = 'ok' | 'stalled' | 'full' | 'gone';

/** L160 L165 Calls into a sound sink connected to the server wait on it now. */
export const blocks = (s: ServerState): boolean => s === 'stalled' || s === 'full';

/** L165 A media element's sound: `quiet` when its pipeline was built while no server could be
 *  reached ("full" or "gone": the sink failed at once and the video plays without sound) or
 *  it has none yet. Only a sink connected to the server waits on it. */
export const holds = (s: ServerState, quiet: boolean): boolean => blocks(s) && !quiet;

/** L165 A new source tears the old pipeline down (`holds`) and builds one that connects now:
 *  that waits on a server that takes the connection and doesn't answer ("stalled"). */
export const holdsLoad = (s: ServerState, quiet: boolean): boolean => s === 'stalled' || holds(s, quiet);

/** L165 A pipeline built now gets no working sink: it plays without sound until reloaded. */
export const buildsQuiet = (s: ServerState): boolean => s !== 'ok';

export interface GateState {
  readonly state: ServerState;
  /** L149 It was gone since it last answered: players lost their connection to it. */
  readonly lost: boolean;
}

/** The next state; `back` once it answers again, with `lost` when it had been gone. */
export function gateStep(prev: GateState, next: ServerState): { s: GateState; back: boolean; lost: boolean } {
  const lost = prev.lost || next === 'gone';
  if (next === 'ok') return { s: { state: 'ok', lost: false }, back: prev.state !== 'ok', lost };
  return { s: { state: next, lost }, back: false, lost: false };
}

/** What a player was asked to do while the server didn't answer, done once it's back. */
export interface Owed {
  /** A new source (reopen, swap, new quality) or, L149, a rebuild after the server was gone. */
  readonly load?: boolean;
  /** To the live point; `play` says whether playing. */
  readonly live?: boolean;
  /** A seek inside the rewind VOD. */
  readonly seek?: number;
  /** The last play or pause asked for. */
  readonly play?: boolean;
}

/** Play or pause asked for. */
export const owePlay = (o: Owed, play: boolean): Owed => ({ ...o, play });

/** The play/pause button: flips what's owed, or what the player does now. */
export const oweToggle = (o: Owed, paused: boolean): Owed => ({ ...o, play: o.play === undefined ? paused : !o.play });
