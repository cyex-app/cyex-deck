// V118-105 A player that starts over with a new video element: the sound output stopped or hung and
// came back (L148, V118-66, V118-75). The new engine knew nothing of the old one, so a player the
// user had paused played by itself, and the quality they had picked was the setting's again.

export interface Was<C> {
  /** The channel or video and the account it played as. */
  readonly key: string;
  readonly choice: C;
  /** Paused, or not started yet. */
  readonly paused: boolean;
}

/** What the old engine leaves the new one; null for the first start, another channel or account. */
export function again<C>(was: Was<C> | null, key: string): Was<C> | null {
  return was?.key === key ? was : null;
}
