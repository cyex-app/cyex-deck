// V115-S3 While an area scrolls, and REST_MS after, what passes under a resting pointer starts no
// hover: no card zoom, no quick buttons, no tooltip, no peek. The area gets `data-scrolling` and
// tokens.css turns pointer events off for its children; the area itself still takes the wheel.
// A real pointer move ends it at once. Chromium's own moves after a scroll (same spot) don't.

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
  node.addEventListener('scroll', onscroll, { passive: true });
  node.addEventListener('pointermove', onmove, { passive: true });
  node.addEventListener('pointerdown', end, { passive: true });
  return {
    destroy() {
      end();
      node.removeEventListener('scroll', onscroll);
      node.removeEventListener('pointermove', onmove);
      node.removeEventListener('pointerdown', end);
    },
  };
}
