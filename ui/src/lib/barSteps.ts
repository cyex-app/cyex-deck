// V118-P6 A bar that runs down (a pin, a Hype Train) or fills up (a story) in steps too small to
// see. `linear` has the page drawn at the fastest screen's rate for as long as the bar shows, 360
// times a second for one that moves 20 px a minute; `steps()` draws only when it moves.

/** Quarter device pixels, so a bar that gets twice as wide still moves by half ones. */
const PER_PX = 4;

/** How many steps a bar `px` wide takes over `ms`: 60 a second at most. */
export function stepsFor(px: number, dpr: number, ms: number): number {
  return Math.max(1, Math.min(Math.ceil(px * dpr * PER_PX), Math.floor(ms * 0.06)) || 1);
}

/** The easing for `node.animate`. A bar without a width yet (its tab isn't shown) counts as wide as the window. */
export function barSteps(node: HTMLElement, ms: number): string {
  return `steps(${stepsFor(node.offsetWidth || innerWidth, devicePixelRatio, ms)})`;
}
