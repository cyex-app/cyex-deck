// V118-32 The Twitch block list (Settings → Ignores).

import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

import type { BlockChange } from './bindings/BlockChange';
import type { BlockedUser } from './bindings/BlockedUser';
import type { PersonPicture } from './bindings/PersonPicture';

export const blocksIpc = {
  /** Everyone the account blocked, the newest first. */
  list: (account: string) => invoke<BlockedUser[]>('blocks_list', { account }),
  set: (account: string, user: BlockedUser, on: boolean) => invoke<void>('blocks_set', { account, user, on }),
  /** Someone was blocked or unblocked anywhere in the app. */
  onChanged: (cb: (c: BlockChange) => void) => listen<BlockChange>('blocks:changed', (e) => cb(e.payload)),
  /** Profile pictures by user id and by login. */
  pictures: (ids: string[], logins: string[]) => invoke<PersonPicture[]>('people_pictures', { ids, logins }),
};
