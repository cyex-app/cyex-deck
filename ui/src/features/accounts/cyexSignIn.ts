// V117-25 What the cyex pop-up says when the account has no cyex session yet: Twitch's check
// wasn't finished, answered for another Twitch user, or cyex didn't take its answer. Trying
// again opens Twitch's check once more.

import type { CyexView } from '../../ipc/cyex';

export type CheckNeed = { text: string; button: string };

export function checkNeed(v: CyexView): CheckNeed | null {
  if (v.state === 'unconfirmed') return { text: 'Confirm it’s you on Twitch to use cyex cosmetics.', button: 'Confirm' };
  if (v.state === 'otherUser') return { text: 'That’s a different Twitch account.', button: 'Try again' };
  if (v.state === 'refused') return { text: 'cyex didn’t take Twitch’s answer.', button: 'Try again' };
  return null;
}
