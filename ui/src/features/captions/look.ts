import type { CaptionRequest } from './contract.ts';
import type { Geometry } from './geometry.ts';

export type Look = Geometry & CaptionRequest & {
  align: 'start' | 'center' | 'end';
  font: string;
  weight: number;
  color: string;
  outline: 'none' | 'thin' | 'thick';
  back: string;
  backOpacity: number;
  contrast: 'custom' | 'adaptive' | 'solid';
};

export const defaults: Look = {
  source: 'auto', spoken: 'auto', show: 'original',
  place: { x: .5, y: 1 }, width: .76, maxLines: 2, align: 'center', font: 'app',
  size: 1, weight: 600, color: '#ffffff', outline: 'thick', back: '#000000', backOpacity: 0, contrast: 'custom',
};

/** The box behind the text. Off is a custom box without opacity: only the outline is left. */
export const boxes = ['off', 'adaptive', 'solid', 'custom'] as const;
export type Box = (typeof boxes)[number];
export const boxOf = (l: Look): Box => (l.contrast === 'custom' && l.backOpacity === 0 ? 'off' : l.contrast);
export function boxChange(l: Look, box: Box): Partial<Look> {
  return box === 'off' ? { contrast: 'custom', backOpacity: 0 } : { contrast: box, backOpacity: l.backOpacity || .82 };
}

/** Width of the text's outline in px. Half of it lies outside the letters. */
export function stroke(outline: Look['outline'], font: number) {
  if (outline === 'none') return 0;
  return outline === 'thin' ? Math.max(1, font * .07) : Math.max(2, font * .14);
}

export function resolveLook(global: Look, local?: Partial<Look> | null): Look {
  return { ...global, ...local };
}

export function draft<T>(save: (value: T) => void) {
  let latest: T | undefined;
  return {
    set(value: T) { latest = value; },
    cancel() { latest = undefined; },
    finish() {
      const value = latest;
      latest = undefined;
      if (value !== undefined) save(value);
    },
  };
}
