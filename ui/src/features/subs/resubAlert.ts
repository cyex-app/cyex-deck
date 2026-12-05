// V113-07 (reworks 1.28) The sub anniversary banner: its words, and when it shows.
// "Show on next visit" hides it while the chat stays open (component state, nothing kept).
// "Skip this month's alert" keeps the resub token id per account and channel on this PC, so
// the banner stays away until Twitch hands out the next token.

const KEY = 'cyex.resubSkips';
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

function read(): Skips {
  try {
    const v: unknown = JSON.parse(localStorage.getItem(KEY) ?? '[]');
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
