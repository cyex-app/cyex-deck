// V114 A chat's lines and the set of their ids, kept in step (room.svelte.ts). A batch copies the
// list once and changes the copy; nothing builds a Set of every line or copies the list twice per
// 50 ms batch (with a full scrollback that was about 1.000 ids and two copies, 20 times a second).

type Line = { id: string; ts: number; sender?: unknown };

/** One batch of changes to `list`. `ids` holds the id of every line in the list and is kept in step. */
export class Batch<T extends Line> {
  list: T[];
  /** The list is a copy made for this batch: it changed, and it may be changed in place. */
  changed = false;
  private readonly ids: Set<string>;

  constructor(list: T[], ids: Set<string>) {
    this.list = list;
    this.ids = ids;
  }

  private own(): T[] {
    if (!this.changed) {
      this.list = this.list.slice();
      this.changed = true;
    }
    return this.list;
  }

  /** A new line at the end. A repeated id would break the keyed list and stop the chat (T3). */
  add(m: T): void {
    if (this.ids.has(m.id)) return;
    this.own().push(m);
    this.ids.add(m.id);
  }

  /** Every line through `fn`; `null` keeps it. With `id`, only that line (nothing when it isn't here). */
  edit(fn: (m: T) => T | null, id?: string): void {
    if (id !== undefined) {
      if (!this.ids.has(id)) return;
      const list = this.own();
      const i = list.findIndex((m) => m.id === id);
      const next = i === -1 ? null : fn(list[i]);
      if (next) list[i] = next;
      return;
    }
    const list = this.own();
    for (let i = 0; i < list.length; i++) {
      const next = fn(list[i]);
      if (next) list[i] = next;
    }
  }

  remove(id: string): void {
    if (!this.ids.has(id)) return;
    const list = this.own();
    const i = list.findIndex((m) => m.id === id);
    if (i !== -1) list.splice(i, 1);
    this.ids.delete(id);
  }

  wipe(): void {
    this.list = [];
    this.changed = true;
    this.ids.clear();
  }

  /** C24 Missed lines go before the first chat line that's newer. */
  merge(missed: readonly T[]): void {
    for (const m of missed) {
      if (this.ids.has(m.id)) continue;
      const list = this.own();
      const at = list.findIndex((x) => x.sender && x.ts > m.ts);
      list.splice(at === -1 ? list.length : at, 0, m);
      this.ids.add(m.id);
    }
  }
}

/** V114-M44 `added` history lines put above the list, then `cut` off its front: the cut takes those
 *  first (the oldest, never on screen), so only what it takes past them left the chat. `above`: how
 *  many of them stayed. */
export function aboveCut(added: number, cut: number): { dropped: number; above: number } {
  const own = Math.min(added, Math.max(0, cut));
  return { dropped: Math.max(0, cut) - own, above: added - own };
}

/** `list` cut to its newest `max`, the cut lines' ids taken out of `ids`. `owned`: a copy made for
 *  this change, cut in place. `cut`: how many lines left the front. */
export function capLines<T extends Line>(list: T[], ids: Set<string>, max: number, owned: boolean): { list: T[]; cut: number } {
  const cut = list.length - max;
  if (cut <= 0) return { list, cut: 0 };
  for (let i = 0; i < cut; i++) ids.delete(list[i].id);
  if (!owned) return { list: list.slice(cut), cut };
  list.splice(0, cut);
  return { list, cut };
}
