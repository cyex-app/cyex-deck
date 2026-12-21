// V103-13 The settings registry: every setting you can find in Settings, with its page,
// name, hint and other words for it. A new setting gets an entry in its group's file
// (`app.ts`, `account.ts`, `chat.ts`, `watching.ts`, `streaming.ts`) and `setting="<id>"`
// on its row; `registry.test.ts` fails until both are there.

import { platform } from '../../../lib/platform.ts';
import { ACCOUNT } from './account.ts';
import { APP } from './app.ts';
import { BADGES } from './badges.ts';
import { CHAT } from './chat.ts';
import type { Entry } from './entry';
import { OUTGOING } from './outgoing.ts';
import { SERVICES } from './services.ts';
import { STREAMING } from './streaming.ts';
import { USERCARD } from './usercard.ts';
import { WATCHING } from './watching.ts';

export type { Entry } from './entry';
export { GROUPS, PAGES, pageOf, type Page, type PageId } from './pages.ts';

export const ENTRIES: readonly Entry[] = [...APP, ...ACCOUNT, ...CHAT, ...OUTGOING, ...USERCARD, ...BADGES, ...WATCHING, ...STREAMING, ...SERVICES];

/** S2 Each hotkey is a result of its own, read from the hotkey list so new ones show up
 * without an entry. Rows on the Hotkeys page carry `hotkey:<action>`. */
export function hotkeyEntries(actions: Record<string, { label: string; default: string; global?: boolean }>): Entry[] {
  // L4 No keys that work in other apps (Wayland): their rows aren't shown, so aren't found.
  return Object.entries(actions)
    .filter(([, a]) => platform.globalHotkeys || !a.global)
    .map(([id, a]) => ({
      id: `hotkey:${id}`,
      page: 'hotkeys' as const,
      label: a.label,
      description: a.global ? 'Works while another app is in front.' : a.default ? `${a.default} unless you change it.` : undefined,
      keywords: ['hotkey', 'shortcut', 'keys'],
      anchor: 'hotkeys.bindings',
    }));
}
