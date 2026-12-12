// V114-47 "Star in the miner" from a tab's menu (1.44 "Mine first" before): starred channels
// go first by the Starred channels rule. No limit of two any more.

import type { MenuEntry } from '../../components/menu.svelte';
import type { TabChannel } from '../../ipc/bindings/TabChannel';
import { minerIpc } from '../../ipc/miner';
import { accounts } from '../../lib/accounts.svelte';
import { errorText } from '../../lib/errors';
import { settings } from '../../lib/settings.svelte';
import { toast } from '../../lib/toast.svelte';

async function set(c: TabChannel, on: boolean): Promise<void> {
  try {
    await minerIpc.star({ id: c.id, login: c.login, name: c.name }, on);
    if (on) toast.success(`${c.name} is starred in the miner.`);
  } catch (e) {
    toast.error(errorText(e));
  }
}

/** The menu entry for a tab's channels, or null without an account that can mine. */
export function starEntry(channels: TabChannel[]): MenuEntry | null {
  if (!channels.length || !accounts.list.some((a) => a.features.includes('miner'))) return null;
  const starred = settings.v.miner.starred.map((c) => c.id);
  if (channels.length === 1) {
    const c = channels[0];
    const on = starred.includes(c.id);
    return { label: 'Star in the miner', icon: 'pickaxe', checked: on, run: () => void set(c, !on) };
  }
  return {
    label: 'Star in the miner',
    icon: 'pickaxe',
    items: channels.map((c) => {
      const on = starred.includes(c.id);
      return { label: c.name, checked: on, run: () => void set(c, !on) };
    }),
  };
}

/** The old name, kept for the tab menu's caller. */
export const mineFirstEntry = starEntry;
