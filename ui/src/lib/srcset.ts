// An <img>'s `srcset`, set only once the image belongs to the page. Svelte fills a row's
// attributes while its clone still belongs to the <template>'s inert document. With a srcset,
// Chromium then registers the image's viewport listener on that document, and leaving the page
// only removes it from the page's own list: the inert document kept every such image, and with
// it the whole closed row (chat search: ~24.000 DOM nodes per open and close). Use
// `use:srcset={set}` in place of `srcset={set}`.

/** The parts of an <img> this needs; a plain object in tests. */
export interface SrcsetImg {
  ownerDocument: unknown;
  setAttribute(name: string, value: string): void;
  removeAttribute(name: string): void;
}

export function srcset(img: SrcsetImg, value: string | null | undefined) {
  let want = value;
  let wait = 0;
  const apply = () => {
    wait = 0;
    if (typeof document !== 'undefined' && img.ownerDocument !== document) {
      // Not adopted yet (actions run after insertion, so rarely): try again next frame.
      wait = requestAnimationFrame(apply);
      return;
    }
    if (want) img.setAttribute('srcset', want);
    else img.removeAttribute('srcset');
  };
  apply();
  return {
    update(next: string | null | undefined) {
      want = next;
      if (!wait) apply();
    },
    destroy() {
      if (wait) cancelAnimationFrame(wait);
    },
  };
}
