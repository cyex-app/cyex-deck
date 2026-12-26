// Provider badges, 7TV paints and BTTV name effects by user (1.37-1.39). Names ask as
// they're drawn, in batches; changes arrive from Rust, so a paint that shows up after a
// message still lands on it. Each paint becomes one CSS class, made the first time a
// name asks for it (L2: pushed looks carry paints of users nobody draws).

import { SvelteMap } from 'svelte/reactivity';

import type { BadgeDef } from '../../ipc/bindings/BadgeDef';
import type { Look } from '../../ipc/bindings/Look';
import type { Looks } from '../../ipc/bindings/Looks';
import type { PaintStyle } from '../../ipc/bindings/PaintStyle';
import { emotesIpc } from '../../ipc/emotes';
import { applyAnswer, applyPushed } from './lookMap';
import { FontLoader } from './nameFont';
import { CappedMap } from '../../lib/capped';
import { paintClassOf } from './paintGate';
import { loadAll, loadPicture, paintOn, paintUrls } from './paintPics';
import { loadVia } from '../../lib/sevenTvCdn';

const BATCH_MS = 60;
/** V114 Paints known but not drawn, and paint names, kept at most. 7TV has a few hundred paints, so
 *  these only bind if ids stop repeating (pushed looks carry the paints of everyone, drawn or not). */
export const MAX_PENDING = 1000;
export const MAX_PAINT_NAMES = 2000;
const sleep = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));
/** Paint ids are 7TV ULIDs; anything else never becomes a class name. */
export const SAFE_ID = /^[0-9A-Za-z]{1,40}$/;

/** V1051-03 Both CSS rules of a paint. `.still` also matches inside any still container. */
export function paintRuleList(p: PaintStyle): string[] {
  const rule = (sel: string, css: string) => `${sel}{${css.replace(/[{}<]/g, '')}}`;
  return [rule(`.paint-${p.id}`, p.css), ...(p.still ? [rule(`.still .paint-${p.id}`, p.still)] : [])];
}

export function paintRules(p: PaintStyle): string {
  return paintRuleList(p).join('') + '\n';
}

class LooksStore {
  private users = new SvelteMap<string, Look | null>();
  private badges = new SvelteMap<string, BadgeDef>();
  private queue = new Set<string>();
  private timer: ReturnType<typeof setTimeout> | undefined;
  /** Paints with their rules in the sheet. */
  private paints = new Set<string>();
  /** L2 Paints known but not drawn yet: their rules go in on first use. */
  private pending = new CappedMap<string, PaintStyle>(MAX_PENDING);
  /** V1051-03 Bumped when the preview defines a new paint, so a line already drawn picks it up. */
  private defined = $state(0);
  private definedN = 0;
  /** V109-F78 Paints whose rules are in the sheet (a name wears the class only then). */
  private ready = new Set<string>();
  /** Bumped when rules land after the picture loads, so names asking before redraw. */
  private readyTick = $state(0);
  /** V101-36 Paint names by id, for the tip on a painted name. */
  private paintNames = new CappedMap<string, string>(MAX_PAINT_NAMES);
  /** V118-97 Bumped when a name font is here. */
  private fontTick = $state(0);
  private fonts = new FontLoader(
    async (family, url) => {
      const face = await new FontFace(family, `url(${JSON.stringify(url)})`).load();
      document.fonts.add(face);
      return () => void document.fonts.delete(face);
    },
    () => this.fontTick++,
  );
  private sheet: HTMLStyleElement | null = null;
  private started = false;

  /** What a user wears; asks Rust the first time. */
  look(userId: string): Look | null {
    const l = this.users.get(userId);
    if (l === undefined) this.request(userId);
    return l ?? null;
  }

  badge(provider: string, id: string): BadgeDef | undefined {
    return this.badges.get(`${provider}:${id}`);
  }

  /** CSS class for a paint, or `null` if it can't be drawn. */
  paintClass(id: string | null): string | null {
    void this.defined;
    void this.readyTick;
    if (!id) return null;
    if (!this.paints.has(id)) {
      const p = this.pending.get(id);
      if (!p) return null;
      this.insert([p]);
    }
    return paintClassOf(id, this.ready);
  }

  /** V118-97 The font family for a name font (`wornFont`), or null while it isn't here. */
  fontFamily(id: string | null): string | null {
    if (!id) return null;
    void this.fontTick;
    return this.fonts.family(id);
  }

  /** V101-36 What 7TV calls a paint. */
  paintName(id: string | null): string | null {
    return (id && this.paintNames.get(id)) || null;
  }

  start(): () => void {
    if (this.started) return () => {};
    this.started = true;
    const off = emotesIpc.onLooks((l) => this.apply(l, true));
    const sets = emotesIpc.onBadgeSets(() => this.refresh());
    return () => {
      void off.then((f) => f());
      void sets.then((f) => f());
    };
  }

  /** A change to the cross-provider artwork map can affect any cached look. */
  private refresh() {
    for (const id of this.users.keys()) this.queue.add(id);
    if (this.queue.size) this.timer ??= setTimeout(() => this.flush(), BATCH_MS);
  }

  private request(id: string) {
    if (!id) return;
    this.queue.add(id);
    this.timer ??= setTimeout(() => this.flush(), BATCH_MS);
  }

  private async flush() {
    this.timer = undefined;
    const ids = [...this.queue];
    this.queue.clear();
    // Marked as asked right away so nothing asks twice.
    for (const id of ids) if (!this.users.has(id)) this.users.set(id, null);
    // V108-N06 Rust answers for 500 at a time.
    for (let i = 0; i < ids.length; i += 500) {
      try {
        this.apply(await emotesIpc.looks(ids.slice(i, i + 500)), false);
      } catch {
        // Lookups are best effort; names just stay plain.
      }
    }
  }

  /** `pushed`: a change from Rust. Only users already drawn here are kept (V107-M4). */
  private apply(l: Looks, pushed: boolean) {
    this.note(l.paints);
    this.fonts.note(l.fonts);
    for (const b of l.badges) {
      const key = b.provider + ':' + b.id;
      const prev = this.badges.get(key);
      if (!prev || prev.title !== b.title || prev.image1x !== b.image1x ||
          prev.image2x !== b.image2x || prev.image4x !== b.image4x ||
          prev.imageLarge !== b.imageLarge || prev.stillLarge !== b.stillLarge ||
          prev.still !== b.still || prev.color !== b.color || prev.replaces !== b.replaces) {
        this.badges.set(key, b);
      }
    }
    if (pushed) applyPushed(this.users, l.users);
    else applyAnswer(this.users, l.users);
  }

  /** V1051-03 Definitions without users (the cosmetics preview's paint and badge). */
  define(paints: PaintStyle[], badges: BadgeDef[]) {
    this.note(paints);
    if (this.insert(paints)) this.defined = ++this.definedN;
    for (const b of badges) this.badges.set(`${b.provider}:${b.id}`, b);
  }

  /** Notes names and the paints not drawn yet. */
  private note(paints: PaintStyle[]) {
    for (const p of paints) {
      if (p.name.trim()) this.paintNames.set(p.id, p.name.trim());
      if (!this.paints.has(p.id) && SAFE_ID.test(p.id)) this.pending.set(p.id, p);
    }
  }

  /** Puts the rules of new paints in the sheet; true if any were new. insertRule adds one
   *  rule without parsing the whole sheet again (L2: appended text re-parsed all of it). */
  private insert(paints: PaintStyle[]): boolean {
    let any = false;
    for (const p of paints) {
      if (this.paints.has(p.id) || !SAFE_ID.test(p.id)) continue;
      this.paints.add(p.id);
      this.pending.delete(p.id);
      // 1.37 Picture paints wait for their pictures (paintPics.ts); a failed CSS picture never recovers.
      const urls = paintUrls(p);
      if (urls.length) {
        // V116-16 From the picked host; a picture the mirror misses comes from 7TV's (sevenTvCdn.ts).
        const used = new Map<string, string>();
        const load = async (u: string) => {
          const got = await loadVia(u, loadPicture);
          if (got) used.set(u, got);
          return !!got;
        };
        void loadAll(urls, load, sleep).then(() => {
          this.addRules(paintOn(p, used));
          this.readyTick++;
        });
      } else this.addRules(p);
      any = true;
    }
    return any;
  }

  private addRules(p: PaintStyle) {
    this.sheet ??= document.head.appendChild(document.createElement('style'));
    const sheet = this.sheet.sheet;
    for (const r of paintRuleList(p)) {
      try {
        sheet?.insertRule(r, sheet.cssRules.length);
      } catch {
        // A rule the engine can't read: that name just stays plain.
      }
    }
    this.ready.add(p.id);
  }
}

export const looks = new LooksStore();
