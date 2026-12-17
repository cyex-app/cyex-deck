import type { Look } from './look.ts';

// White text at alpha >= .90 black backing reaches 7:1 even for linear compositing.
export function adapt(previous: number, light: number) {
  const target = .9 + Math.min(1, Math.max(0, light)) * .1;
  if (Math.abs(target - previous) < .006) return previous;
  return target > previous ? target : Math.max(target, previous - .012);
}
export function colors(look: Look, opacity: number) {
  return look.contrast === 'custom' ? look : {
    color: '#ffffff', back: '#000000', backOpacity: look.contrast === 'solid' ? 1 : Math.max(.9, opacity),
  };
}

export function brightness(pixels: Uint8ClampedArray) {
  let max = 0;
  for (let i = 0; i < pixels.length; i += 4) {
    max = Math.max(max, (.2126 * pixels[i] + .7152 * pixels[i + 1] + .0722 * pixels[i + 2]) / 255);
  }
  return max;
}
