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
  size: 1, weight: 600, color: '#ffffff', outline: 'none', back: '#000000', backOpacity: .82, contrast: 'adaptive',
};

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
