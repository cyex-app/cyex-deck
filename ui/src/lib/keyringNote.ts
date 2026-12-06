// L40 Linux with no keyring: once per run, say that sign-ins won't be kept.
// L110 A locked keyring: say where the sign-ins are.

import { invoke } from '@tauri-apps/api/core';

import { toast } from './toast.svelte';

export async function showKeyringNote(): Promise<void> {
  const note = await invoke<'none' | 'locked' | null>('keyring_take_note').catch(() => null);
  if (note === 'none') toast.info("No keyring found. Sign-ins won't be kept after you close the app.", { ms: 12_000 });
  if (note === 'locked') toast.info('Your keyring is locked. Unlock it to load your sign-ins.', { ms: 12_000 });
}
