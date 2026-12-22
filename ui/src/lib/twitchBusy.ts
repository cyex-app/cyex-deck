// V117-18 Twitch's request budget is empty and an action of yours waits for it: one note, gone
// when the wait is over (Rust says so, after the first 2 s).

import { listen, type UnlistenFn } from '@tauri-apps/api/event';

import { toast } from './toast.svelte.ts';

const KEY = 'twitch.busy';
/** The longest wait Rust allows is 60 s; the note never outlives that. */
const LONGEST_MS = 65_000;

/** Shows or clears the note for `busy`; `id` is the toast now showing. */
export function applyBusy(busy: boolean, id: number | undefined): number | undefined {
  if (id !== undefined) toast.dismiss(id);
  return busy ? toast.info('Twitch is busy, retrying', { key: KEY, ms: LONGEST_MS }) : undefined;
}

export function watchTwitchBusy(): Promise<UnlistenFn> {
  let id: number | undefined;
  return listen<boolean>('twitch:busy', (e) => {
    id = applyBusy(e.payload, id);
  });
}
