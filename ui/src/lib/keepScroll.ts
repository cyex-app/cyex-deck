// Views that unmount when you leave them (Home, Discover, Settings) remember where they were
// scrolled for the rest of the session. The list often arrives after the view is back, so the
// saved spot is retried as the content grows, until it's reached, the user scrolls, or 3 s pass.
//
//   <div class="scroll" use:keepScroll={'home'}>
//
// V115-08 One spot per key, and the key can change while the view shows (Discover's places and
// lists each have their own). A spot is the offset, the width and the first card that showed
// (scrollSpot.ts): content that is all there at once (Discover's kept lists) is put back before
// the first paint, and after a resize the same card comes back at the same height. Once reached,
// the spot is only held while what's below settles, then left alone.
//
// V115-S3 These are the long lists, so they also start no hovers while they scroll (scrollHover.ts).

import { pauseHover } from './scrollHover';
import { type Cell, type Spot, estimateIn, firstShown, spotTarget } from './scrollSpot';

const saved = new Map<string, Spot>();
const GIVE_UP_MS = 3000;
/** V115-08 Reached: held this long after the last change below, then left alone. */
const SETTLE_MS = 300;
/** V115-08 The first card is noted this long after scrolling stops (and on a press). */
const NOTE_MS = 150;

export function keepScroll(node: HTMLElement, first: string) {
  let key = first;
  let restoring = false;
  let spot: Spot | undefined;
  let giveUp: ReturnType<typeof setTimeout> | undefined;
  let settle: ReturnType<typeof setTimeout> | undefined;
  let noteTimer: ReturnType<typeof setTimeout> | undefined;
  /** Scrolled since the first card was last noted. */
  let unnoted = false;
  /** Bumped by every key change: a late start for an older key is dropped. */
  let gen = 0;

  const contentTop = (el: Element) => el.getBoundingClientRect().top - node.getBoundingClientRect().top + node.scrollTop;
  const finder = {
    shown: (k: string) => {
      const el = node.querySelector(`[data-key="${CSS.escape(k)}"]`);
      return el && (el as HTMLElement).offsetHeight > 0 ? contentTop(el) : null;
    },
    estimate: (k: string) => estimateIn(node, k, contentTop),
  };

  const stop = () => {
    restoring = false;
    clearTimeout(giveUp);
    clearTimeout(settle);
    seen.disconnect();
    resize.disconnect();
  };

  // Reached and quiet: this is where the view is now.
  const settled = () => {
    stop();
    if (spot) saved.set(key, { top: node.scrollTop, width: node.clientWidth, anchor: spot.anchor });
  };

  const apply = () => {
    if (!restoring || !spot) return;
    const target = spotTarget(spot, node.clientWidth, finder);
    if (Math.abs(node.scrollTop - target) >= 1) node.scrollTop = target;
    clearTimeout(settle);
    if (Math.abs(node.scrollTop - target) < 2) settle = setTimeout(settled, SETTLE_MS);
  };

  const seen = new MutationObserver(apply);
  const resize = new ResizeObserver(apply);

  const begin = () => {
    stop();
    spot = saved.get(key);
    if (!spot || (spot.top <= 0 && !spot.anchor)) return;
    restoring = true;
    seen.observe(node, { childList: true, subtree: true });
    resize.observe(node);
    for (const child of node.children) resize.observe(child);
    giveUp = setTimeout(stop, GIVE_UP_MS);
    // Now if the content is there, again once the rest of this update has run, and next frame.
    apply();
    queueMicrotask(apply);
    requestAnimationFrame(apply);
  };

  /** Notes the first card that shows, for the spot. */
  const note = () => {
    clearTimeout(noteTimer);
    unnoted = false;
    const s = saved.get(key);
    if (restoring || !s || !node.isConnected || !node.clientHeight) return;
    const top = node.getBoundingClientRect().top;
    const cells: Cell[] = [];
    for (const el of node.querySelectorAll('[data-key]')) {
      const r = el.getBoundingClientRect();
      cells.push({ key: (el as HTMLElement).dataset.key ?? '', top: r.top - top, bottom: r.bottom - top });
    }
    saved.set(key, { ...s, anchor: firstShown(cells) });
  };

  const onScroll = () => {
    // Our own jumps while restoring don't count as the user's spot.
    if (restoring) return;
    // The card noted before no longer matches the offset: none until it's noted again.
    saved.set(key, { top: node.scrollTop, width: node.clientWidth, anchor: null });
    unnoted = true;
    clearTimeout(noteTimer);
    noteTimer = setTimeout(note, NOTE_MS);
  };
  // The user took over: stop pulling the view back. A press may leave the view (a card opens a
  // tab), so the first card is noted now.
  const onUser = () => {
    if (restoring) stop();
    if (unnoted) note();
  };
  const onWheel = () => {
    if (restoring) stop();
  };
  node.addEventListener('scroll', onScroll, { passive: true });
  node.addEventListener('wheel', onWheel, { passive: true });
  node.addEventListener('pointerdown', onUser, { passive: true });
  node.addEventListener('keydown', onUser);
  // Not in Settings: its fields and sliders need the press itself, not only the click.
  const hover = key === 'settings' ? { destroy() {} } : pauseHover(node);

  begin();

  return {
    /** V115-08 Another place in the same view: its own spot, or the top for a new one. */
    update(next: string) {
      if (next === key) return;
      // Not noted here: the new place may already show. The press that changed it noted the card.
      clearTimeout(noteTimer);
      unnoted = false;
      stop();
      key = next;
      spot = undefined;
      // No saving until the new place is in (the old content leaving moves the offset).
      restoring = true;
      const mine = ++gen;
      // After the rest of this update, so the new place's content is in.
      queueMicrotask(() => {
        if (mine !== gen) return;
        restoring = false;
        if (saved.has(key)) begin();
        else node.scrollTop = 0;
      });
    },
    destroy() {
      gen++;
      stop();
      clearTimeout(noteTimer);
      hover.destroy();
      node.removeEventListener('scroll', onScroll);
      node.removeEventListener('wheel', onWheel);
      node.removeEventListener('pointerdown', onUser);
      node.removeEventListener('keydown', onUser);
    },
  };
}

/** Back to the top the next time the view opens (and now, if it's open: set scrollTop too). */
export function forgetScroll(key: string): void {
  saved.delete(key);
}
