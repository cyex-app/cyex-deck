// V118-76 Where a VOD starts.

/** Where a video was last, and what it had been opened with. */
export interface Seen {
  readonly id: string;
  readonly at: number;
  readonly time: number;
}

/** Seconds to start at. The same video starting over (a new video element after the sound output
 *  stopped) goes on where it was; else the time asked for. Null: the saved spot decides. */
export function startOf(seen: Seen | null, id: string, at: number): number | null {
  if (seen && seen.id === id && seen.at === at) return seen.time;
  return at > 0 ? at : null;
}
