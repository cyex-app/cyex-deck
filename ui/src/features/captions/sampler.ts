import type { Rect } from '../player/videoRect.ts';
import { adapt } from './contrast.ts';

export function region(p: Rect, b: Rect, width: number, height: number): [number, number, number, number] {
  const x = width / p.width, y = height / p.height;
  return [(b.left - p.left) * x, (b.top - p.top) * y, b.width * x, b.height * y];
}
export function eligible(s: { enabled: boolean; text: boolean; visible: boolean; paused: boolean }) {
  return s.enabled && s.text && s.visible && !s.paused;
}
type Clock = (tick: () => void, delay: number) => () => void;
export function sample(read: () => number, show: (alpha: number) => void, clock: Clock) {
  let alpha = 1;
  let stop: (() => void) | undefined;
  function tick() {
    try {
      alpha = adapt(alpha, read());
      show(alpha);
      stop = clock(tick, 500);
    } catch {
      show(1);
    }
  }
  tick();
  return () => stop?.();
}
