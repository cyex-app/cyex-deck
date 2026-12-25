// V116-24 Settings › Online services: one switch per group of optional services, the same groups
// as the installer's page. A group drives existing settings and adds none. Off sets each of them
// off; on sets them back to their defaults (all on). Some on and some off (changed one by one on
// their own pages) is "Partly on". Rust keeps the same map (crates/settings/src/services.rs, its
// tests read this file) and applies the installer's choices at first start.

import type { Partition } from '../../ipc/bindings/Partition';
import type { PageId } from './registry/pages';

export interface ServiceGroup {
  id: string;
  label: string;
  /** What turning it off changes, for the user. */
  off: string;
  /** Where its switches are one by one. */
  page: PageId;
  /** `partition.path` of each setting it drives: a boolean, or one of `CHOICES`. */
  keys: readonly string[];
  keywords: readonly string[];
}

/** V118-34 Settings that are a choice with an `off`, and what turns them on (their default). */
const CHOICES: Record<string, string> = { 'player.offlineScreens': 'animated' };

export const SERVICE_GROUPS: readonly ServiceGroup[] = [
  {
    id: 'emotes',
    label: '7TV, BTTV and FFZ',
    off: 'Off: chat shows only Twitch’s own emotes and badges.',
    page: 'emotes',
    keys: [
      'chat.seventvEmotes',
      'chat.bttvEmotes',
      'chat.ffzEmotes',
      'chat.badges.seventv',
      'chat.badges.bttv',
      'chat.badges.ffz',
      'chat.paints.seventv',
    ],
    keywords: ['7tv', 'bttv', 'betterttv', 'ffz', 'frankerfacez', 'third party'],
  },
  {
    id: 'presence',
    label: '7TV and BTTV presence',
    off: 'Off: others don’t see your 7TV paint and badges. Nothing changes for you.',
    page: 'emotes',
    keys: ['chat.sharePresence'],
    keywords: ['presence', '7tv', 'bttv'],
  },
  {
    id: 'cyex',
    label: 'cyex.tv and cyex badges',
    off: 'Off: no cyex.tv emotes, paints, badges, name fonts or offline screens, and no cyex badges.',
    page: 'emotes',
    keys: ['chat.cyextvEmotes', 'chat.cyextvCosmetics', 'chat.cyextvBadges', 'chat.cyextvFonts', 'player.offlineScreens', 'chat.badges.cyex'],
    keywords: ['cyex.tv', 'cyex badges', 'offline screens', 'founder', 'prism', 'plus'],
  },
  {
    id: 'history',
    label: 'Chat history',
    off: 'Off: chats start empty when you join.',
    page: 'chat',
    keys: ['chat.history', 'chat.historyFromLogs'],
    keywords: ['recent messages', 'history', 'logs.cyex.app', 'zneix', 'backlog'],
  },
  {
    id: 'links',
    label: 'Link previews',
    off: 'Off: links stay plain, with no previews or cards.',
    page: 'chat',
    keys: ['chat.linkPreviews'],
    keywords: ['links', 'embed', 'preview', 'cards', 'braize'],
  },
  {
    id: 'usercard',
    label: 'Usercard lookups',
    off: 'Off: usercards show less: no sub status, last stream, verified bot, roles elsewhere or earlier names.',
    page: 'usercard',
    keys: ['chat.usercard.sub', 'chat.usercard.lastLive', 'chat.usercard.verifiedBot', 'chat.usercard.roles', 'chat.usercard.names'],
    keywords: ['usercard', 'ivr', 'roles.tv', 'name history', 'sub status'],
  },
  {
    id: 'updates',
    label: 'Update check',
    off: 'Off: no notice of new versions. You update by hand.',
    page: 'about',
    keys: ['general.updates.check'],
    keywords: ['updates', 'github', 'new version'],
  },
  {
    id: 'points',
    label: 'Points while watching',
    off: 'Off: watching in the app earns no channel points.',
    page: 'miner',
    keys: ['miner.watchingEarns'],
    keywords: ['channel points', 'points', 'watching', 'miner'],
  },
];

export type ServiceState = 'on' | 'off' | 'mixed';

const isOn = (v: unknown): boolean => v === true || (typeof v === 'string' && v !== 'off');

function read(values: Record<string, unknown>, key: string): unknown {
  return key.split('.').reduce<unknown>((v, k) => (v && typeof v === 'object' ? (v as Record<string, unknown>)[k] : undefined), values);
}

export function serviceState(values: Record<string, unknown>, g: ServiceGroup): ServiceState {
  const on = g.keys.filter((k) => isOn(read(values, k))).length;
  return on === 0 ? 'off' : on === g.keys.length ? 'on' : 'mixed';
}

/** One merge patch per partition that sets every key of the group to `on`. */
export function servicePatches(g: ServiceGroup, on: boolean): Partial<Record<Partition, Record<string, unknown>>> {
  const out: Partial<Record<Partition, Record<string, unknown>>> = {};
  for (const key of g.keys) {
    const [partition, ...path] = key.split('.');
    let slot = (out[partition as Partition] ??= {});
    path.slice(0, -1).forEach((k) => (slot = (slot[k] ??= {}) as Record<string, unknown>));
    slot[path[path.length - 1]] = key in CHOICES ? (on ? CHOICES[key] : 'off') : on;
  }
  return out;
}

/** Where the notice lives for people (the same text as PRIVACY.md, which the installer shows). */
export const PRIVACY_URL = 'https://cyex.app/deck/privacy/#app';
