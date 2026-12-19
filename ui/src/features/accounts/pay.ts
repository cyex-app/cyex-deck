// V116-26 Payments and subs (owner, 2026/12/19): the wallet, subscriptions, Bits, gifting and
// payment methods need the Twitch sign-in AND Twitch's own login in the account's Twitch window.
// Adding an account stays in the browser; this is unlocked once in the app: Sign in with Twitch
// runs in the account's window (its login stays there), then Extra Twitch features, when missing,
// are an Authorize click in that same signed-in window. Pure, unit tested.

import type { AccountView } from '../../ipc/bindings/AccountView';
import { gqlUsable } from '../../lib/gate.ts';

/** A step of the Unlock: Twitch's login in the app (with the Twitch sign-in), then the extra features. */
export type PayStep = 'login' | 'extra';

/** `pages`: the account's Twitch window holds Twitch's login. The Twitch sign-in counts as Rust
 * reports it (the `wallet` feature: a usable Sign in with Twitch token). */
export function payUnlocked(a: Pick<AccountView, 'features'> | undefined, pages: boolean): boolean {
  return pages && !!a?.features.includes('wallet');
}

/** What the Unlock still runs, in order. Empty: nothing to do. */
export function payLeft(a: Pick<AccountView, 'features' | 'gql'>, pages: boolean): PayStep[] {
  const out: PayStep[] = [];
  if (!payUnlocked(a, pages)) out.push('login');
  if (!gqlUsable(a)) out.push('extra');
  return out;
}

/** The card's line for the row. */
export function payLine(a: Pick<AccountView, 'features'>, pages: boolean): { text: string; tone: 'ok' | 'muted' } {
  if (payUnlocked(a, pages)) return { text: 'Unlocked in the app', tone: 'ok' };
  return { text: 'Wallet, subscriptions, Bits, gifting and payment methods. One Twitch sign-in in the app.', tone: 'muted' };
}

/** V116-26 Why a step didn't finish, for the dialog. `login`: Twitch's sign-in page went through
 * but left no login in the window (the fallback login didn't finish either). */
export const PAY_NOTES = {
  login: 'Twitch’s login didn’t stay in the app window.',
  extra: 'Extra Twitch features weren’t authorized. Try again to add them.',
} as const;
