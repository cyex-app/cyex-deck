// L40 Linux with no keyring: once per run, say that sign-ins won't be kept.

import { invoke } from '@tauri-apps/api/core';

import { toast } from './toast.svelte';

export async function showKeyringNote(): Promise<void> {
  const none = await invoke<boolean>('keyring_take_note').catch(() => false);
  if (none) toast.info("No keyring found. Sign-ins won't be kept after you close the app.", { ms: 12_000 });
}
