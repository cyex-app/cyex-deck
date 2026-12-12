// V114-07 One channel's Shield Mode for a view (the mod view, the stream manager's Modes
// card): Rust keeps the one state (`moderation::shield`), this listens to it. Make it while a
// component starts. Turning on goes through `asking` (the confirm box); off runs at once.

import type { Shield } from '../../ipc/bindings/Shield';
import { modIpc } from '../../ipc/moderation';
import { errorText } from '../../lib/errors';
import { toast } from '../../lib/toast.svelte';
import { shieldItem } from './shieldMenu';
import type { MenuItem } from '../../components/menuItems';

export class ShieldState {
  on = $state(false);
  by = $state<string | null>(null);
  busy = $state(false);
  /** The confirm box is open. */
  asking = $state(false);
  private channelId: string | null = null;
  private login: () => string;
  private account: () => string;

  constructor(login: () => string, account: () => string) {
    this.login = login;
    this.account = account;
    $effect(() => {
      const l = login();
      const a = account();
      let gone = false;
      let stop: (() => void) | undefined;
      this.channelId = null;
      this.on = false;
      this.by = null;
      // Listening first, then the read, so a change in between isn't missed.
      modIpc
        .onShield((s) => s.channelId === this.channelId && this.apply(s))
        .then(async (u) => {
          if (gone) return u();
          stop = u;
          this.channelId = await modIpc.channelId(l);
          const s = gone ? null : await modIpc.shield(a, l);
          if (!gone && s) {
            this.channelId = s.channelId;
            this.apply(s);
          }
        })
        .catch(() => {});
      return () => {
        gone = true;
        stop?.();
      };
    });
  }

  private apply(s: Shield) {
    this.on = s.on;
    this.by = s.by ?? null;
  }

  private async set(on: boolean) {
    if (this.busy) return;
    this.busy = true;
    try {
      await modIpc.setShield(this.account(), this.login(), on);
    } catch (e) {
      toast.error(errorText(e));
    } finally {
      this.busy = false;
    }
  }

  /** From the confirm box. */
  confirm() {
    this.asking = false;
    void this.set(true);
  }

  item(): MenuItem {
    return shieldItem({ on: this.on, busy: this.busy, ask: () => (this.asking = true), off: () => void this.set(false) });
  }
}
