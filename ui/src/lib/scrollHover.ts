// V115-S3 While an area scrolls, and REST_MS after, what passes under a resting pointer starts no
// hover: no card zoom, no quick buttons, no tooltip, no peek. The area gets `data-scrolling` and
// tokens.css turns pointer events off for its children; the area itself still takes the wheel.
// A real pointer move ends it at once. Chromium's own moves after a scroll (same spot) don't.
// A press during it lands on the area (its children take no pointer events yet), so the click,
// middle click or right-click that follows is handed to what is under the pointer: nothing is lost.

export const REST_MS = 150;

export interface Timers {
  set(fn: () => void, ms: number): unknown;
  clear(t: unknown): void;
}

const real: Timers = {
  set: (fn, ms) => setTimeout(fn, ms),
  clear: (t) => clearTimeout(t as ReturnType<typeof setTimeout>),
};

type Area = Pick<HTMLElement, 'toggleAttribute' | 'addEventListener' | 'removeEventListener'>;

export function pauseHover(node: Area, timers: Timers = real) {
  let timer: unknown;
  let on = false;
  let at = '';
  const set = (v: boolean) => {
    if (v === on) return;
    on = v;
    node.toggleAttribute('data-scrolling', v);
  };
  const end = () => {
    timers.clear(timer);
    timer = undefined;
    set(false);
  };
  const onscroll = () => {
    set(true);
    timers.clear(timer);
    timer = timers.set(end, REST_MS);
  };
  const onmove = (e: PointerEvent) => {
    const was = at;
    at = `${e.clientX},${e.clientY}`;
    if (on && was && was !== at) end();
  };
  // The press came while the children took no pointer events: what it was meant for.
  let meant: Element | null = null;
  const onpress = (e?: PointerEvent) => {
    const hit = on && !!e && e.target === (node as unknown);
    end();
    meant = null;
    if (!hit || typeof document === 'undefined') return;
    const under = document.elementFromPoint(e.clientX, e.clientY);
    if (under && under !== (node as unknown)) meant = under;
  };
  const onclick = (e: MouseEvent) => {
    const to = meant;
    if (e.type !== 'contextmenu') meant = null;
    if (!to || !e.isTrusted || e.target !== (node as unknown) || !to.isConnected) return;
    if (e.type === 'contextmenu') meant = null;
    e.stopPropagation();
    e.preventDefault();
    to.dispatchEvent(
      new MouseEvent(e.type, {
        bubbles: true,
        cancelable: true,
        composed: true,
        view: window,
        detail: e.detail,
        clientX: e.clientX,
        clientY: e.clientY,
        screenX: e.screenX,
        screenY: e.screenY,
        button: e.button,
        buttons: e.buttons,
        ctrlKey: e.ctrlKey,
        shiftKey: e.shiftKey,
        altKey: e.altKey,
        metaKey: e.metaKey,
      }),
    );
  };
  const CLICKS = ['click', 'auxclick', 'contextmenu'] as const;
  node.addEventListener('scroll', onscroll, { passive: true });
  node.addEventListener('pointermove', onmove, { passive: true });
  node.addEventListener('pointerdown', onpress as EventListener, { passive: true });
  for (const t of CLICKS) node.addEventListener(t, onclick as EventListener, true);
  return {
    destroy() {
      end();
      node.removeEventListener('scroll', onscroll);
      node.removeEventListener('pointermove', onmove);
      node.removeEventListener('pointerdown', onpress as EventListener);
      for (const t of CLICKS) node.removeEventListener(t, onclick as EventListener, true);
    },
  };
}
