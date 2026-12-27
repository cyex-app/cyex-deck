// V117-25 What the cyex pop-up says when the account has no cyex session yet: Twitch's check
// wasn't finished, answered for another Twitch user, or cyex didn't take its answer. Trying
// again opens Twitch's check once more.
// V119-26 Also while the check waits for the user (`waiting`), and when Twitch's page didn't come
// up. The browser way is offered in every one of them.

import type { CyexCheckStage } from '../../ipc/bindings/CyexCheckStage.ts';
import type { CyexView } from '../../ipc/cyex';
import { formatNumber } from '../../lib/format.ts';

export const USE_BROWSER = 'Use your browser instead';

export type CheckNeed = { text: string; button: string };

export function checkNeed(v: CyexView): CheckNeed | null {
  if (v.state === 'unconfirmed') return { text: 'Confirm it’s you on Twitch to use cyex cosmetics.', button: 'Confirm' };
  if (v.state === 'noPage') return { text: 'Twitch’s page didn’t open.', button: 'Try again' };
  if (v.state === 'otherUser') return { text: 'That’s a different Twitch account.', button: 'Try again' };
  if (v.state === 'elsewhere') return { text: 'That page doesn’t open in the Twitch window.', button: 'Try again' };
  if (v.state === 'noAnswer') return { text: 'Twitch’s check ran out of time.', button: 'Try again' };
  if (v.state === 'badAnswer') return { text: 'Twitch’s answer didn’t fit.', button: 'Try again' };
  if (v.state === 'refused') return { text: 'cyex didn’t take Twitch’s answer.', button: 'Try again' };
  return null;
}

/** cyex takes no more sign-ins right now (429): when to try again. Twitch isn't asked again then. */
export function busyText(minutes: number | null): string {
  const when = minutes === null ? 'in a few minutes' : minutes === 1 ? 'in a minute' : `in ${formatNumber(minutes)} minutes`;
  return `Too many sign-ins right now. Try again ${when}.`;
}

/** While the check waits for the user; null while it runs hidden (the skeleton stays). */
export function waiting(stage: CyexCheckStage | null): { text: string; show: string; other: string } | null {
  if (stage === 'window') return { text: 'Confirm it’s you in the Twitch window that opened.', show: 'Show window', other: USE_BROWSER };
  if (stage === 'blocked') return { text: 'That page doesn’t open in the Twitch window.', show: 'Show window', other: USE_BROWSER };
  if (stage === 'stuck') return { text: 'Twitch’s page doesn’t go on.', show: 'Show window', other: USE_BROWSER };
  if (stage === 'browser') return { text: 'Confirm it’s you in your browser.', show: 'Open again', other: 'Cancel' };
  return null;
}
