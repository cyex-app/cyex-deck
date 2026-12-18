// V116-SG14 The account asked "Also sign in on Twitch's pages?" right now, if any (rule in
// alsoPages.ts). What was waiting behind it (the 7TV question) runs once it's answered.

import type { Place } from '../../ipc/bindings/Place';
import type { TokenKind } from '../../ipc/bindings/TokenKind';
import { asksPages, readPagesNotNow, savePagesNotNow } from './alsoPages';

class AlsoPages {
  asking = $state<string | null>(null);
  private notNow = readPagesNotNow();
  private next: (() => void) | null = null;

  /** `true` when it asks; `next` runs after the answer. */
  added(kind: TokenKind, place: Place, userId: string, connected: boolean, next: () => void): boolean {
    if (!asksPages(kind, place, connected, this.notNow.includes(userId))) return false;
    this.asking = userId;
    this.next = next;
    return true;
  }

  /** "Sign in" closes the prompt; the caller runs what waited once the sign-in ended. */
  take(): (() => void) | null {
    const next = this.next;
    this.asking = null;
    this.next = null;
    return next;
  }

  later(): void {
    const id = this.asking;
    this.take()?.();
    if (!id || this.notNow.includes(id)) return;
    this.notNow = [...this.notNow, id];
    savePagesNotNow(this.notNow);
  }
}

export const alsoPages = new AlsoPages();
