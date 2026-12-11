// V114-07 Shield Mode in a ⋯ menu (the mod view's and the stream manager's Modes card): never
// one click away. Turning it on opens a confirm box; turning it off runs at once.

import type { MenuItem } from '../../components/menuItems.ts';

export interface ShieldMenu {
  /** On, as far as known. */
  on: boolean;
  busy: boolean;
  /** Opens the confirm box. */
  ask: () => void;
  off: () => void;
}

export function shieldItem(s: ShieldMenu): MenuItem {
  return s.on
    ? { label: 'Turn off Shield Mode', icon: 'shield', disabled: s.busy, run: s.off }
    : { label: 'Turn on Shield Mode…', icon: 'shield', disabled: s.busy, run: s.ask };
}

/** The chip's hover: who turned it on, when known. */
export const shieldHint = (by: string | null | undefined): string => (by ? `Shield Mode on, turned on by ${by}.` : 'Shield Mode is on.');
