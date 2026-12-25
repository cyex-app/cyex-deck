// V118-97 cyex.tv name fonts (their ADR 0094): the shape of a subscriber's name. The files are on
// cdn.cyex.tv; each loads once, when the first name on screen wears it. Until then, and after a
// failure, the name keeps the normal font. Pure, so it's testable without runes.

import type { Look } from '../../ipc/bindings/Look';
import type { NameFont } from '../../ipc/bindings/NameFont';
import { cyextvOn } from '../../lib/cyextv.ts';

/** The files hold these only: a name with anything else keeps the normal font as a whole. */
const LETTERS = /^[A-Za-z0-9_]+$/;
/** A failed font is asked for again by a later name, not sooner than this. */
export const RETRY_MS = 60_000;

export const familyOf = (id: string) => `cyex-name-${id}`;

/** The font id a shown name wants, or null for the normal font. */
export function wornFont(look: Look | null | undefined, name: string, c: { cyextvFonts: boolean }, ready?: boolean): string | null {
  const id = look?.cyextvFont;
  return id && cyextvOn(c.cyextvFonts, ready) && LETTERS.test(name) ? id : null;
}

/** Loads each font once. `load` puts it on the page, `onReady` redraws the names waiting for it. */
export class FontLoader {
  private urls = new Map<string, string>();
  /** Id → the address being loaded or loaded. */
  private asked = new Map<string, string>();
  private failed = new Map<string, number>();
  private ready = new Set<string>();
  private load: (family: string, url: string) => Promise<unknown>;
  private onReady: () => void;
  private now: () => number;

  constructor(load: (family: string, url: string) => Promise<unknown>, onReady: () => void, now: () => number = Date.now) {
    this.load = load;
    this.onReady = onReady;
    this.now = now;
  }

  /** Where the fonts of the looks just read are. */
  note(fonts: NameFont[] | undefined) {
    for (const f of fonts ?? []) this.urls.set(f.id, f.url);
  }

  /** The family once its font is here, else null; the first ask loads it. */
  family(id: string | null): string | null {
    if (!id) return null;
    const url = this.urls.get(id);
    if (url && this.asked.get(id) !== url && this.now() - (this.failed.get(id) ?? -RETRY_MS) >= RETRY_MS) this.fetch(id, url);
    return this.ready.has(id) ? familyOf(id) : null;
  }

  private fetch(id: string, url: string) {
    this.asked.set(id, url);
    this.load(familyOf(id), url).then(
      () => {
        this.failed.delete(id);
        this.ready.add(id);
        this.onReady();
      },
      () => {
        this.asked.delete(id);
        this.failed.set(id, this.now());
      },
    );
  }
}
