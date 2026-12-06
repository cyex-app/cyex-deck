// V113-07 (reworks 1.28) The sub anniversary banner: its words, and when it shows.
// "Hide until next visit" (and the countdown running out, V113-10) keeps when it was hidden,
// per account and channel on this PC: it comes back once the channel starts a new stream,
// even with the app open the whole time. "Skip this month's alert" keeps the resub token id,
// so the banner stays away until Twitch hands out the next token.

const KEY = 'cyex.resubSkips';
const LATER_KEY = 'cyex.resubLater';
/** V113-10 How long the banner stays on screen before it hides itself (like twitch.tv). */
export const AUTO_HIDE_MS = 60_000;
/** Pairs kept; the oldest go first. */
export const SKIPS_CAP = 200;

export type Skips = [key: string, token: string][];

export function alertKey(account: string, login: string): string {
  return `${account}:${login.toLowerCase()}`;
}

/** The list with this chat's skip set to `token` (one per chat, newest last, capped). */
export function withSkip(list: Skips, key: string, token: string, cap = SKIPS_CAP): Skips {
  return [...list.filter(([k]) => k !== key), [key, token] as [string, string]].slice(-cap);
}

/** Whether the banner shows for this token. */
export function showsAlert(token: string | null, skippedToken: string | null, hiddenForVisit: boolean): boolean {
  return token !== null && !hiddenForVisit && token !== skippedToken;
}

function read(store = KEY): Skips {
  try {
    const v: unknown = JSON.parse(localStorage.getItem(store) ?? '[]');
    if (!Array.isArray(v)) return [];
    return v.filter((p): p is [string, string] => Array.isArray(p) && typeof p[0] === 'string' && typeof p[1] === 'string');
  } catch {
    return [];
  }
}

export const resubSkips = {
  /** The token skipped in this chat, if any. */
  get(key: string): string | null {
    return read().find(([k]) => k === key)?.[1] ?? null;
  },
  set(key: string, token: string): void {
    try {
      localStorage.setItem(KEY, JSON.stringify(withSkip(read(), key, token)));
    } catch {
      // Not kept: the banner comes back after a restart.
    }
  },
};

/** V113-10 When "Hide until next visit" was picked (or the countdown ran out) in each chat. */
export const resubLater = {
  get(key: string): number | null {
    const v = Number(read(LATER_KEY).find(([k]) => k === key)?.[1]);
    return Number.isFinite(v) && v > 0 ? v : null;
  },
  set(key: string, at: number): void {
    try {
      localStorage.setItem(LATER_KEY, JSON.stringify(withSkip(read(LATER_KEY), key, String(at))));
    } catch {
      // Not kept: the banner comes back after a restart.
    }
  },
};

/** V113-10 Hidden until the next visit: until a stream starts after it was hidden. A channel
 *  that is offline, or still on the same stream, keeps it hidden. */
export function hiddenUntilStream(hiddenAt: number | null, streamStartedAt: string | null | undefined): boolean {
  if (hiddenAt === null) return false;
  const start = streamStartedAt ? Date.parse(streamStartedAt) : NaN;
  return !(start > hiddenAt);
}

/** V113-10 The countdown bar's fill, 1 when it starts and 0 when the banner hides. */
export function countdownLeft(elapsedMs: number, totalMs = AUTO_HIDE_MS): number {
  return Math.min(1, Math.max(0, 1 - elapsedMs / totalMs));
}

/** "It's your 24-month sub anniversary!" */
export function anniversaryText(months: number, gift: boolean, fmt: (n: number) => string = String): string {
  return `It’s your ${fmt(months)}-month ${gift ? 'gift sub' : 'sub'} anniversary!`;
}

/** "Let Name know you've been subbed for 24 months." */
export function shareText(channel: string, months: number, fmt: (n: number) => string = String): string {
  return `Let ${channel} know you’ve been subbed for ${fmt(months)} month${months === 1 ? '' : 's'}.`;
}

/** "Show my 12-month streak in the message" */
export function streakLabel(streak: number, fmt: (n: number) => string = String): string {
  return `Show my ${fmt(streak)}-month streak in the message`;
}
