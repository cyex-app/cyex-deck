// V113-25 Chat lines off screen are skipped (content-visibility: auto, Line.svelte) and keep the
// height they last drew at. After the text size, emote size or emote alignment changes, every
// line draws once at the new size, so lines further up don't overlap or jump as they scroll in.

let pending = 0;

export function redrawLines(root: HTMLElement = document.documentElement): void {
  root.toggleAttribute('data-lines-all', true);
  cancelAnimationFrame(pending);
  // Two frames: one to lay the lines out, one for the browser to keep their new sizes.
  pending = requestAnimationFrame(() => {
    pending = requestAnimationFrame(() => root.toggleAttribute('data-lines-all', false));
  });
}
