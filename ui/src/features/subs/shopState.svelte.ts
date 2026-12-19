// V116-SG The one Subscribe and Gift pop-up (from a stream header or /sub, /gift) and which
// channels sell subs (asked once per channel and run, for the header's buttons).

import { subsIpc } from '../../ipc/subs';
import type { ShopAsk } from './shop';

export interface ShopOpen {
  account: string;
  login: string;
  ask: ShopAsk;
  /** A /gift or /sub line's problem, shown on top. */
  note?: string;
}

class ShopState {
  open = $state<ShopOpen | null>(null);
  /** Login → sells subs; missing = not asked yet. */
  sells = $state<Record<string, boolean>>({});
  /** Login → tier now ("1000"), set after a read; the header says "Subscribed". */
  subbed = $state<Record<string, string | null>>({});
  /** V116-38 Goes up when a checkout ended: the Subscriptions page reads again. */
  changed = $state(0);
  private asking = new Set<string>();
  private following = false;

  /** V116-38 After a checkout (subscribe, resub, gift) the channel's standing and the
   *  Subscriptions page read again; the account's emotes are read in Rust. Once per page. */
  follow() {
    if (this.following) return;
    this.following = true;
    void subsIpc
      .onChanged((c) => {
        const key = `${c.account}:${c.login.toLowerCase()}`;
        delete this.subbed[key];
        this.checkSub(c.account, c.login);
        this.changed++;
      })
      .catch(() => (this.following = false));
  }

  show(account: string, login: string, ask: ShopAsk, note?: string) {
    this.open = { account, login: login.toLowerCase(), ask, note };
  }

  close() {
    this.open = null;
  }

  /** The account's tier in a channel, read once per run for the header ("Subscribed · Tier 2"). */
  checkSub(account: string, login: string) {
    const key = `${account}:${login.toLowerCase()}`;
    if (key in this.subbed || this.asking.has(key)) return;
    this.asking.add(key);
    subsIpc
      .channel(account, login.toLowerCase())
      .then((c) => (this.subbed[key] = c?.sub?.tier ?? null))
      .catch(() => {})
      .finally(() => this.asking.delete(key));
  }

  /** Asks Twitch once per channel and run; a failure is asked again later. */
  check(login: string) {
    const key = login.toLowerCase();
    if (key in this.sells || this.asking.has(key)) return;
    this.asking.add(key);
    subsIpc
      .sells(key)
      .then((v) => (this.sells[key] = v))
      .catch(() => {})
      .finally(() => this.asking.delete(key));
  }
}

export const shopState = new ShopState();
