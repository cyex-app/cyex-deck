// V114-53 A channel's own switches: the three-state controls and what gets saved.

import type { ChatPresence } from '../../ipc/bindings/ChatPresence';
import type { MinerChannelSwitches } from '../../ipc/bindings/MinerChannelSwitches';

export type Tri = 'default' | 'on' | 'off';
export type ChatChoice = 'default' | ChatPresence;
export type BoolSwitch = 'raids' | 'drops' | 'moments' | 'streak';

export const triOf = (v: boolean | null | undefined): Tri => (v == null ? 'default' : v ? 'on' : 'off');
export const triValue = (t: Tri): boolean | null => (t === 'default' ? null : t === 'on');
export const chatValue = (c: ChatChoice): ChatPresence | null => (c === 'default' ? null : c);

/** "Default (on)": what following the global setting means right now. */
export const defaultLabel = (global: boolean): string => `Default (${global ? 'on' : 'off'})`;
export const chatDefaultLabel = (global: ChatPresence): string => `Default (${global})`;

/** Any switch set to something of its own. */
export function hasOverride(o: MinerChannelSwitches | undefined): boolean {
  return !!o && (o.raids != null || o.drops != null || o.moments != null || o.streak != null || o.chat != null);
}

/** The whole set to send after one change; a Default goes as null. */
export function withChange<K extends keyof MinerChannelSwitches>(
  cur: MinerChannelSwitches | undefined,
  key: K,
  value: MinerChannelSwitches[K],
): MinerChannelSwitches {
  return {
    raids: cur?.raids ?? null,
    drops: cur?.drops ?? null,
    moments: cur?.moments ?? null,
    streak: cur?.streak ?? null,
    chat: cur?.chat ?? null,
    [key]: value ?? null,
  };
}
