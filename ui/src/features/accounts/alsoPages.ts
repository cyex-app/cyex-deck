// V116-SG14 "Also sign in on Twitch's pages?": Sign in with Twitch in the browser leaves the
// browser's own twitch.tv login there; paying, gifting and managing subs in the app need one
// twitch.tv login in the account's Twitch window. Asked once, right after that sign-in, so it
// never comes as a surprise at checkout. "Not now" is remembered per account on this PC. Pure
// apart from the storage calls.

import type { Place } from '../../ipc/bindings/Place';
import type { TokenKind } from '../../ipc/bindings/TokenKind';

const KEY = 'cyex.pagesNotNow';

/** Only Sign in with Twitch in the browser: an app-window sign-in keeps its login (V108-K1, V113-11). */
export function asksPages(kind: TokenKind, place: Place, connected: boolean, notNow: boolean): boolean {
  return kind === 'helix' && place === 'browser' && !connected && !notNow;
}

export function readPagesNotNow(): string[] {
  try {
    const v: unknown = JSON.parse(localStorage.getItem(KEY) ?? '[]');
    return Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string') : [];
  } catch {
    return [];
  }
}

export function savePagesNotNow(ids: string[]): void {
  try {
    localStorage.setItem(KEY, JSON.stringify(ids.slice(-50)));
  } catch {
    // Not remembered: asked again after the next sign-in.
  }
}
