// L23 `el.checkVisibility()` needs WebKit 17.4; older WebKitGTK throws on it. Same answer
// where it exists, a layout read where it doesn't.

type Checks = HTMLElement & { checkVisibility?: () => boolean };

/** Whether `el` is drawn: not `display: none` itself or in an ancestor. */
export function isVisible(el: Element): boolean {
  const native = (el as Checks).checkVisibility;
  if (typeof native === 'function') return native.call(el);
  // checkVisibility's defaults don't look at visibility, so neither does this (L11).
  return el.getClientRects().length > 0;
}
