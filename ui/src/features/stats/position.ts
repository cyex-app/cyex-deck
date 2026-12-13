// V115-ST3 Where in the broadcast a live player's picture is, in seconds since it started.

export interface LiveEngine {
  /** The playing frame's program date time (ms), when the stream carries one. */
  readonly playingDate: number | null;
  /** Seconds behind the live point, when known. */
  readonly behind: number | null;
}

export interface LiveRewind {
  /** Rewound: the rewind VOD or the replay plays. */
  readonly inVod: boolean;
  /** Seconds since the stream started, where the player is. */
  readonly pos: number;
}

/** Rewound: the rewind's position. Else the frame's date minus the start, else now minus the
 *  start minus how far behind live. Null without a usable start. */
export function livePosition(
  engine: LiveEngine | null | undefined,
  rewind: LiveRewind | null | undefined,
  startedAt: string | null | undefined,
  now: number = Date.now(),
): number | null {
  if (rewind?.inVod && Number.isFinite(rewind.pos)) return Math.max(0, rewind.pos);
  const start = startedAt ? Date.parse(startedAt) : NaN;
  if (!Number.isFinite(start)) return null;
  const date = engine?.playingDate;
  if (typeof date === 'number' && Number.isFinite(date) && date > start) return (date - start) / 1000;
  return Math.max(0, (now - start) / 1000 - (engine?.behind ?? 0));
}
