import type { Grip } from './geometry.ts';

export function gesture() {
  let active: { id: number; mode: Grip | 'move'; x: number; y: number } | undefined;
  return {
    begin(id: number, mode: Grip | 'move', x: number, y: number) {
      active = { id, mode, x, y };
    },
    delta(id: number, x: number, y: number) {
      return active?.id === id ? { mode: active.mode, dx: x - active.x, dy: y - active.y } : null;
    },
    end(id?: number) {
      if (!active || (id !== undefined && id !== active.id)) return false;
      active = undefined;
      return true;
    },
  };
}
