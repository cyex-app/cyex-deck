// V108-04 Which accounts are signed in on Twitch's pages in the app (wallet, subscriptions,
// Bits, payment methods, clip editor). V116-26 Signing in there is the Unlock (Payments and subs).

import { subsIpc } from '../../ipc/subs';

class TwitchPages {
  connected = $state<string[]>([]);
  private started = false;

  /** Loads once and follows changes. */
  watch(): void {
    if (this.started) return;
    this.started = true;
    subsIpc.connected().then((ids) => (this.connected = ids)).catch(() => {});
    void subsIpc.onConnected((ids) => (this.connected = ids));
  }

  has(userId: string): boolean {
    return this.connected.includes(userId);
  }
}

export const twitchPages = new TwitchPages();
