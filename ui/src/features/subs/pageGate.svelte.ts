// V116-SG14 Twitch's own pages (the Subscriptions page's Manage, Resubscribe and Payment methods,
// the chat menu's Subscribe, the account menu's wallet and Bits) open only in a Twitch window that
// is signed in to twitch.tv. Without that, an explained step asks for the one sign-in first
// (PageSignIn), never Twitch's login over the page.

import { subsIpc, type TwitchPage } from '../../ipc/subs';
import { errorText } from '../../lib/errors';
import { toast } from '../../lib/toast.svelte';

export interface PageAsk {
  account: string;
  kind: TwitchPage;
  login: string | null;
}

class PageGate {
  ask = $state<PageAsk | null>(null);
  busy = $state(false);
  note = $state('');

  /** Opens the page, or asks for the sign-in first. `what`: for the error line ("open the wallet"). */
  async open(account: string, kind: TwitchPage, login: string | null = null, what?: string): Promise<void> {
    try {
      if (await subsIpc.webSession(account)) {
        await subsIpc.page(account, kind, login);
        return;
      }
      this.note = '';
      this.ask = { account, kind, login };
    } catch (e) {
      toast.error(errorText(e, what));
    }
  }

  /** Twitch's login in the account's window; the same window then shows the page. */
  async signIn(): Promise<void> {
    const ask = this.ask;
    if (!ask || this.busy) return;
    this.busy = true;
    this.note = '';
    try {
      if (await subsIpc.pageSignIn(ask.account, ask.kind, ask.login)) {
        if (this.ask === ask) this.ask = null;
        return;
      }
      this.note = 'Sign-in didn’t finish.';
    } catch (e) {
      this.note = errorText(e) || 'Sign-in didn’t finish.';
    } finally {
      this.busy = false;
    }
  }

  close(): void {
    this.ask = null;
    this.note = '';
  }
}

export const pageGate = new PageGate();
