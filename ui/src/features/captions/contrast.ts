import type { Look } from './look.ts';

// The sampler returns an upper bound on luminance. White text needs a backing
// no brighter than .10. Never let release smoothing delay the safety floor.
export function adapt(previous: number, light: number) {
  const l = Math.min(1, Math.max(0, light));
  const floor = l > .098 ? 1 - .098 / l : 0;
  const target = Math.max(floor, Math.min(.32 + l * 1.55, .9 + .1 * l));
  if (previous >= floor && Math.abs(target - previous) < .006) return previous;
  return Math.max(target, previous - .08);
}

function luminance(hex: string) {
  const channel = (i: number) => {
    const v = parseInt(hex.slice(i,i+2),16)/255;
    return v <= .04045 ? v/12.92 : ((v+.055)/1.055)**2.4;
  };
  return .2126*channel(1)+.7152*channel(3)+.0722*channel(5);
}

export function colors(look: Look, opacity: number) {
  if (look.contrast === 'custom') return look;
  if (look.contrast === 'solid') return { color:'#ffffff', back:'#000000', backOpacity:1 };
  const color = luminance(look.color) >= .32 ? look.color : '#ffffff';
  const limit = (luminance(color)+.05)/7-.05;
  const back = luminance(look.back) < limit ? look.back : '#000000';
  // At most .098 of video light remains behind the adjusted black layer.
  // Scale the transparency down for coloured text and non-black backings.
  const headroom = Math.max(0, limit-luminance(back));
  const floor = 1 - (1-opacity)*Math.min(1,headroom/.098);
  return {color,back,backOpacity:Math.max(look.backOpacity,floor)};
}

export function brightness(pixels: Uint8ClampedArray) {
  let max = 0;
  for (let i = 0; i < pixels.length; i += 4) {
    max = Math.max(max, (.2126 * pixels[i] + .7152 * pixels[i + 1] + .0722 * pixels[i + 2]) / 255);
  }
  return max;
}
