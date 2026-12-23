import type { Grip } from './geometry.ts';

/** V118-47 Pixels a press may wander and still be no drag. */
const SLOP = 3;

export function gesture() {
  let active: { id: number; mode: Grip | 'move'; x: number; y: number; moved?: boolean } | undefined;
  return {
    begin(id: number, mode: Grip | 'move', x: number, y: number) {
      active = { id, mode, x, y };
    },
    delta(id: number, x: number, y: number) {
      if (active?.id !== id) return null;
      const dx = x - active.x, dy = y - active.y;
      active.moved ||= Math.hypot(dx, dy) >= SLOP;
      return active.moved ? { mode: active.mode, dx, dy } : null;
    },
    end(id?: number) {
      if (!active || (id !== undefined && id !== active.id)) return false;
      active = undefined;
      return true;
    },
  };
}
