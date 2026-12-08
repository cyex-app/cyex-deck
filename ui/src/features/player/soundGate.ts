// L148 The sound server's state as the pages see it, and what a player owes once it's back.
// Pure parts of soundGate.svelte.ts and the engine's hold (tested).

export type ServerState = 'ok' | 'stalled' | 'gone';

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
