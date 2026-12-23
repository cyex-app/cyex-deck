// V118-32 Profile pictures for lists of people, by user id or login. Each person is asked for once
// per run, when their row is drawn; the rows of one look go out in one call.

import { SvelteMap } from 'svelte/reactivity';

import { blocksIpc } from '../../../ipc/blocks';
import { CappedSet, setCapped } from '../../../lib/capped';

/** Rows drawn within this time share a call. */
const GATHER_MS = 40;
const MAX = 3000;

class Pictures {
  private map = new SvelteMap<string, string>();
  /** Plain, so asking during a render doesn't write state. */
  private asked = new CappedSet<string>(MAX);
  private ids: string[] = [];
  private logins: string[] = [];
  private timer: ReturnType<typeof setTimeout> | undefined;

  /** The picture's URL; `null` until it's here, or when there's none (the letter shows). */
  of(id: string | null, login: string): string | null {
    const key = id ? `#${id}` : login;
    if (key && !this.asked.has(key)) {
      this.asked.add(key);
      if (id) this.ids.push(id);
      else this.logins.push(login);
      this.timer ??= setTimeout(() => this.ask(), GATHER_MS);
    }
    return this.map.get(key) ?? null;
  }

  private ask() {
    const [ids, logins] = [this.ids, this.logins];
    [this.ids, this.logins, this.timer] = [[], [], undefined];
    blocksIpc
      .pictures(ids, logins)
      .then((list) => {
        const byName = new Set(logins);
        for (const p of list) {
          setCapped(this.map, `#${p.id}`, p.url, MAX);
          if (byName.has(p.login)) setCapped(this.map, p.login, p.url, MAX);
        }
      })
      .catch(() => {
        // Asked again when the rows are next drawn.
        for (const id of ids) this.asked.delete(`#${id}`);
        for (const l of logins) this.asked.delete(l);
      });
  }
}

export const pictures = new Pictures();
