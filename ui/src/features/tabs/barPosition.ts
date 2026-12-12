// V110-U52 The rows of the "Tab bar position" submenu. Pure, so a test can check them against the
// menu rules. V115-03 "Above chat" explains itself with `info` (an icon and a tip), not a long hint.

import type { MenuEntry } from '../../components/menuItems';
import type { TabBarSide } from '../../ipc/bindings/TabBarSide';

export function positionItems(now: TabBarSide, set: (side: TabBarSide) => void): MenuEntry[] {
  const side = (label: string, value: TabBarSide, info?: string): MenuEntry => ({ label, info, checked: now === value, run: () => set(value) });
  return [
    side('Top', 'top'),
    side('Above chat', 'aboveChat', 'Only when the chat is beside the stream.'),
    side('Bottom', 'bottom'),
    side('Left', 'left'),
    side('Right', 'right'),
  ];
}
