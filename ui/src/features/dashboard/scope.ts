// V114-20..22 Whether an account's Twitch sign-in holds a scope, so a tool that needs one
// the account lacks can show the Add line instead of a button that fails.

import type { AccountView } from '../../ipc/bindings/AccountView';

export const SCHEDULE_SCOPE = 'channel:manage:schedule';

export function hasScope(a: Pick<AccountView, 'helix' | 'missingScopes'> | undefined, scope: string): boolean {
  return Boolean(a?.helix) && !a?.missingScopes.includes(scope);
}
