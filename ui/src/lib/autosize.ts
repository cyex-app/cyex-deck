// L26 A textarea that grows with its text. Chromium does it in CSS (`field-sizing: content`);
// WebKit before 26.2 doesn't, so this runs only when the CSS can't: `use:autosize={text}`.

/** Whether the CSS already does it (and this stays out). */
export function nativeSizing(css: { supports?: (p: string, v: string) => boolean } | undefined = typeof CSS === 'undefined' ? undefined : CSS): boolean {
  return !!css?.supports?.('field-sizing', 'content');
}

export function autosize(el: HTMLTextAreaElement, _text?: string): { update: (text?: string) => void; destroy: () => void } {
  if (nativeSizing()) return { update() {}, destroy() {} };
  // The stylesheet's max-height caps it; past that the box scrolls.
  const fit = () => {
    el.style.height = 'auto';
    el.style.height = `${el.scrollHeight}px`;
  };
  // Only a new width re-wraps the text; our own height change must not loop.
  let width = el.clientWidth;
  const watch =
    typeof ResizeObserver === 'function'
      ? new ResizeObserver(() => {
          if (el.clientWidth !== width) ((width = el.clientWidth), fit());
        })
      : null;
  watch?.observe(el);
  el.addEventListener('input', fit);
  fit();
  return {
    update: () => queueMicrotask(fit),
    destroy: () => {
      watch?.disconnect();
      el.removeEventListener('input', fit);
    },
  };
}
