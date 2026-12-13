// V115-H2 A card builds its quick buttons (QuickOpen) once it's hovered or focused, and every
// card has them while the keyboard is in use, so Tab and Shift+Tab walk the same buttons as
// before. A Tab sets it before the browser moves focus (the bars are built in between); a
// pointer press clears it.

export const keys = $state({ on: false });

if (typeof document !== 'undefined') {
  document.addEventListener(
    'keydown',
    (e) => {
      if (e.key === 'Tab' && !keys.on) keys.on = true;
    },
    { capture: true },
  );
  document.addEventListener(
    'pointerdown',
    () => {
      if (keys.on) keys.on = false;
    },
    { capture: true, passive: true },
  );
}

/** Calls `fn` once, when the pointer comes onto `node` or focus goes into it. */
export function warm(node: HTMLElement, fn: () => void) {
  const once = () => {
    off();
    fn();
  };
  const off = () => {
    node.removeEventListener('pointerenter', once);
    node.removeEventListener('focusin', once);
  };
  node.addEventListener('pointerenter', once, { passive: true });
  node.addEventListener('focusin', once);
  return { destroy: off };
}
