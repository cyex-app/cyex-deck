// V108-7U What the sign-in dialog says for each step and state. Pure, so it's unit tested.

import type { SevenTvStage } from '../../ipc/bindings/SevenTvStage';
import type { SignIn } from '../../ipc/bindings/SignIn';
import type { Part } from './choice';
import { PAY_NOTES } from '../accounts/pay.ts';

export type StepState = 'waiting' | 'running' | 'done' | 'failed';

export interface Status {
  lead: string;
  detail: string;
}

export interface Context {
  /** V108-7S/7U Where 7TV's window is: hidden first, shown, or past Twitch. */
  stage?: SevenTvStage | null;
  /** Why it failed, when there's more to say. */
  note?: string;
  /** Twitch's code, while one waits for approval. */
  code?: string | null;
  /** Twitch's sign-in page is open. */
  opened?: boolean;
  /** V116-26 The Payments and subs step running now: Twitch's login in the app, or the extra features. */
  phase?: 'login' | 'extra' | null;
}

export function statusOf(part: Part, state: StepState, c: Context = {}): Status {
  if (part === 'seventv') {
    if (state === 'done') return { lead: '7TV is connected.', detail: '' };
    if (state === 'failed') return { lead: 'Couldn’t connect 7TV.', detail: c.note || 'The 7TV window closed before it finished.' };
    if (state === 'waiting') return { lead: 'Connecting 7TV next.', detail: '' };
    if (c.stage === 'window') {
      return { lead: 'Finish signing in in the 7TV window.', detail: 'Sign in with Twitch and allow 7TV. It closes by itself.' };
    }
    if (c.stage === 'connecting') return { lead: 'Connecting to 7TV…', detail: 'Checking it’s your Twitch account.' };
    if (c.stage === 'hidden') return { lead: 'Connecting to 7TV…', detail: 'With your Twitch sign-in. This takes a few seconds.' };
    return { lead: 'Opening the 7TV window…', detail: '' };
  }
  if (state === 'done') return { lead: 'Payments and subs are unlocked.', detail: '' };
  // V116-26 The login went through, only the extra features' Authorize didn't.
  if (state === 'failed' && c.note === PAY_NOTES.extra) return { lead: 'Payments and subs are unlocked.', detail: c.note };
  if (state === 'failed') return { lead: 'Couldn’t unlock payments and subs.', detail: c.note || 'The sign-in didn’t finish.' };
  if (state === 'waiting') return { lead: 'Payments and subs next.', detail: '' };
  // V116-26 The second step runs in the window that is signed in now: no password, one click.
  if (c.phase === 'extra') {
    return c.code
      ? { lead: 'Click Authorize in the Twitch window.', detail: `Extra Twitch features, code ${c.code}. No password needed.` }
      : { lead: 'Opening Extra Twitch features…', detail: 'In the same Twitch window.' };
  }
  if (c.code) return { lead: `Approve ${c.code} in the Twitch window.`, detail: 'It’s copied, paste it if Twitch asks. Then come back here.' };
  if (c.opened) return { lead: 'Sign in to Twitch in the app window.', detail: 'Once. It stays signed in for payments and subs.' };
  return { lead: 'Opening Twitch…', detail: '' };
}

/** Why 7TV's sign-in didn't finish, for the dialog; '' means the window closed first. */
export function sevenTvNote(r: SignIn, name: string): string | null {
  if (r.type === 'done') return null;
  if (r.type === 'otherAccount') return `That’s a different Twitch account than ${name}.`;
  if (r.type === 'failed') return 'Couldn’t reach 7TV. Try again in a moment.';
  return '';
}

/** The run's own line once every step is through. */
export function doneLead(parts: Part[]): string {
  return parts.length > 1 ? 'All set.' : statusOf(parts[0] ?? 'seventv', 'done').lead;
}
