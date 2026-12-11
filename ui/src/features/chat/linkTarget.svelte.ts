// V114-42 Links in view are asked once where they lead (three at a time, Rust keeps the
// answers), only while the setting and link previews are on. Svelte action `revealTarget`
// on a link's `<a>`; `targets` is what the answers say, by link.

import { SvelteMap } from 'svelte/reactivity';

import { chatIpc } from '../../ipc/chat';
import { settings } from '../../lib/settings.svelte';
import { cardsShown } from './linkPreviews';
import { linkQueue } from './linkQueue';
import { movedTo } from './linkTarget';

const ASKED_MAX = 500;
/** Link -> its other address, or '' when it leads nowhere else (so it isn't asked again). */
const targets = new SvelteMap<string, string>();
const ask = linkQueue((url) => chatIpc.resolveLink(url), 3);

/** The address `url` leads to, when known and elsewhere. */
export function targetOf(url: string): string | null {
  return targets.get(url) || null;
}

/** On: the setting is, and previews are (a lookup is what a preview is). */
export function revealing(): boolean {
  return !!settings.v.chat?.showLinkTarget && cardsShown();
}

let seen: IntersectionObserver | null = null;
const urls = new WeakMap<Element, string>();

function observer(): IntersectionObserver {
  return (seen ??= new IntersectionObserver((entries) => {
    for (const e of entries) {
      const url = urls.get(e.target);
      if (!e.isIntersecting || !url || !revealing()) continue;
      seen!.unobserve(e.target);
      if (targets.has(url)) continue;
      ask
        .get(url)
        .then((p) => {
          if (targets.size >= ASKED_MAX) targets.delete(targets.keys().next().value!);
          targets.set(url, movedTo(url, p?.finalUrl) ?? '');
        })
        .catch(() => {});
    }
  }));
}

/** Svelte action: `use:revealTarget={url}`; an empty url watches nothing. */
export function revealTarget(node: HTMLElement, url: string) {
  const watch = (u: string) => {
    if (!u) return;
    urls.set(node, u);
    observer().observe(node);
  };
  watch(url);
  return {
    update(next: string) {
      seen?.unobserve(node);
      urls.delete(node);
      watch(next);
    },
    destroy() {
      urls.delete(node);
      seen?.unobserve(node);
    },
  };
}
