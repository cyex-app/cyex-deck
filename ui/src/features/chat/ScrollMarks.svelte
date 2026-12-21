<!-- V110-C55 Ticks on the chat's scrollbar track, one per highlight, mention or event line, in
     that line's color. One canvas over the track; it is redrawn at most a few times a second,
     when lines or the list's height change, never per frame or per scroll. A press on a tick
     (MessageList asks `pick`) goes to that line.
     V115-S5 Without a marked line nothing is measured; theme colours are read once per change;
     the same ticks aren't drawn again. -->
<script module lang="ts">
  /** Theme colours by token, shared by every chat; emptied when the root's style or theme changes
   *  (design/theme.ts writes both). */
  const colors = new Map<string, string>();
  /** Counts those changes, so a chat redraws in the new colours. */
  let palette = 0;
  let watching = false;

  /** `#rrggbbaa` is read as it is; `--name` from the theme. */
  function paint(token: string): string {
    if (!token.startsWith('--')) return token;
    let c = colors.get(token);
    if (c === undefined) {
      c = getComputedStyle(document.documentElement).getPropertyValue(token).trim() || 'currentColor';
      colors.set(token, c);
    }
    return c;
  }

  function watchPalette() {
    if (watching) return;
    watching = true;
    new MutationObserver(() => {
      colors.clear();
      palette++;
    }).observe(document.documentElement, { attributes: true, attributeFilter: ['style', 'data-theme', 'data-corners'] });
  }
</script>

<script lang="ts">
  import { onDestroy, untrack } from 'svelte';

  import type { ChatMessage } from '../../ipc/bindings/ChatMessage';
  import { settings } from '../../lib/settings.svelte';
  import { FAST_MS, marked, nearest, newMark, place, type Placed, sameTicks, SLOW_MS, type Tick } from './scrollMarks';

  interface Props {
    /** The scrolling list the ticks belong to. */
    list: HTMLElement | undefined;
    /** The element holding the drawn lines. */
    lines: HTMLElement | undefined;
    /** The drawn lines, oldest first. */
    messages: readonly ChatMessage[];
  }

  let { list, lines, messages }: Props = $props();

  /** The scrollbar's width (tokens.css). */
  const TRACK = 11;

  let canvas = $state<HTMLCanvasElement>();
  let ticks: Tick[] = [];
  let timer = 0;
  /** When the pending redraw runs (performance.now()). */
  let due = 0;
  let shown = false;
  /** The palette the canvas was drawn in. */
  let drawnIn = -1;
  /** V110-F84 A redraw skipped while the window was hidden. */
  let owed = false;
  /** The newest line at the last look, to tell when a marked one came in. */
  let seen: string | undefined;

  function draw() {
    timer = 0;
    if (document.hidden) return void (owed = true);
    const el = list;
    const cv = canvas;
    if (!el || !cv) return;
    // V115-S5 Nothing marked: no layout read; a clear canvas stays as it is.
    const wanted = marked(untrack(() => messages));
    if (!wanted.size) {
      if (shown) cv.getContext('2d')?.clearRect(0, 0, cv.width, cv.height);
      ticks = [];
      shown = false;
      return;
    }
    const height = el.clientHeight;
    const content = el.scrollHeight;
    // Nothing to scroll: no ticks.
    const found: Placed[] = [];
    if (content > height + 1 && lines) {
      const top = el.getBoundingClientRect().top - el.scrollTop;
      for (const row of lines.children) {
        const id = (row as HTMLElement).dataset.id;
        const look = id ? wanted.get(id) : undefined;
        if (!id || !look) continue;
        const r = row.getBoundingClientRect();
        if (r.height > 0) found.push({ id, mid: r.top + r.height / 2 - top, ...look });
      }
    }
    const next = place(found, content, height);
    const dpr = devicePixelRatio || 1;
    const w = Math.round(TRACK * dpr);
    const h = Math.round(height * dpr);
    // V115-S5 The same ticks, size and colours: the canvas already shows them.
    const same = sameTicks(next, ticks) && cv.width === w && cv.height === h && drawnIn === palette;
    ticks = next;
    if (same || (!ticks.length && !shown)) return;
    shown = ticks.length > 0;
    drawnIn = palette;
    watchPalette();
    if (cv.width !== w) cv.width = w;
    if (cv.height !== h) cv.height = h;
    // V110-F21 The list's height, not the wrapper's: the pill's reserve makes the wrapper taller.
    cv.style.height = `${height}px`;
    const g = cv.getContext('2d');
    if (!g) return;
    g.clearRect(0, 0, w, h);
    for (const t of ticks) {
      g.fillStyle = paint(t.color);
      g.beginPath();
      g.roundRect(2 * dpr, Math.round((t.y - 1.5) * dpr), 7 * dpr, Math.max(2, 3 * dpr), document.documentElement.dataset.corners === 'rounded' ? 1.5 * dpr : dpr);
      g.fill();
    }
  }

  /** V115-S5 A redraw in SLOW_MS, or FAST_MS when `soon`; one pending at a time, the sooner wins. */
  function schedule(soon = false) {
    if (document.hidden) return void (owed = true);
    const ms = soon ? FAST_MS : SLOW_MS;
    const at = performance.now() + ms;
    if (timer && at >= due) return;
    clearTimeout(timer);
    due = at;
    timer = window.setTimeout(draw, ms);
  }
  onDestroy(() => clearTimeout(timer));

  // New or removed lines, the theme, or the setting turning on.
  $effect(() => {
    const ms = messages;
    void settings.v.appearance.theme;
    untrack(() => {
      const soon = newMark(ms, seen);
      seen = ms.at(-1)?.id;
      schedule(soon);
    });
  });
  // The ResizeObserver and window resize below pass an event: not `soon`.
  const later = () => schedule();

  // Lines growing (emotes loading, wrapping) or the list resizing move the ticks without a new line.
  $effect(() => {
    const els = [list, lines].filter((x): x is HTMLElement => !!x);
    if (!els.length) return;
    const sizes = new ResizeObserver(later);
    els.forEach((x) => sizes.observe(x));
    return () => sizes.disconnect();
  });

  /** The line whose tick is at this pointer position, when it is on the scrollbar. */
  export function pick(clientX: number, clientY: number): string | null {
    if (!list || !ticks.length) return null;
    const r = list.getBoundingClientRect();
    if (clientX < r.right - TRACK) return null;
    return nearest(ticks, clientY - r.top)?.id ?? null;
  }
</script>

<!-- V110-F21 A new pixel ratio (another monitor, zoom) comes with a resize. -->
<svelte:window onresize={later} />
<!-- V110-F84 Redrawn once when the window shows again. -->
<svelte:document
  onvisibilitychange={() => {
    if (!document.hidden && owed) {
      owed = false;
      later();
    }
  }}
/>

<canvas bind:this={canvas} class="marks" width={TRACK} aria-hidden="true"></canvas>

<style>
  .marks {
    position: absolute;
    top: 0;
    right: 0;
    width: 11px;
    height: 100%;
    pointer-events: none;
  }
</style>
