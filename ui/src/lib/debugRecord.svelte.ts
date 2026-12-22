// V116-42 The page's part of the debug report's recording (Settings › About › Debug report):
// UI stutters, window visibility and sound device changes, plus `rec` for the player's events.
// Off (the default): `rec` returns at once and no watcher runs.

import { debugIpc } from '../ipc/debug';
import { everyShown } from './awake';
import { settings } from './settings.svelte';
import { StutterWindow } from './stutter';

/** ms between stutter lines (one line per window, only when something happened). */
const FLUSH_MS = 10_000;
/** ms of each window the frame gaps are measured (cheap: no frame loop the rest of the time). */
const FRAME_SAMPLE_MS = 3_000;

export function diagnosticsOn(): boolean {
  return settings.v.general?.diagnostics === true;
}

/** One event in the recording, while it is on. */
export function rec(kind: string, data: Record<string, unknown>): void {
  if (!diagnosticsOn()) return;
  debugIpc.record(kind, data).catch(() => {});
}

/** Starts the watchers; returns their stop. */
function watch(): () => void {
  const w = new StutterWindow();
  const stops: (() => void)[] = [];
  // Long frames (Chromium) or long tasks: the browser measures them, nothing runs per frame.
  const types = typeof PerformanceObserver !== 'undefined' ? (PerformanceObserver.supportedEntryTypes ?? []) : [];
  const type = types.includes('long-animation-frame') ? 'long-animation-frame' : types.includes('longtask') ? 'longtask' : null;
  if (type) {
    const po = new PerformanceObserver((list) => {
      for (const e of list.getEntries()) w.task(e.duration);
    });
    try {
      po.observe({ type, buffered: false });
      stops.push(() => po.disconnect());
    } catch {
      // Not supported after all: frame gaps still count.
    }
  }
  // Frame gaps: a few seconds of frames per window, only while the window shows.
  let raf = 0;
  let last = 0;
  const frame = (t: number) => {
    if (last) w.gap(t - last);
    last = t;
    raf = requestAnimationFrame(frame);
  };
  const sample = () => {
    if (document.visibilityState !== 'visible') return;
    last = 0;
    raf = requestAnimationFrame(frame);
    setTimeout(() => cancelAnimationFrame(raf), FRAME_SAMPLE_MS);
  };
  const flush = () => {
    const s = w.take();
    if (s) rec('ui', s);
    sample();
  };
  const stopFlush = everyShown(flush, FLUSH_MS);
  sample();
  stops.push(() => {
    stopFlush();
    cancelAnimationFrame(raf);
  });
  const vis = () => rec('visibility', { visible: document.visibilityState === 'visible' });
  document.addEventListener('visibilitychange', vis);
  stops.push(() => document.removeEventListener('visibilitychange', vis));
  // Sound outputs plugged in or out (a count only: device names can be personal).
  const md = navigator.mediaDevices;
  if (md?.addEventListener) {
    const dev = () => {
      void md
        .enumerateDevices()
        .then((d) => rec('audio-devices', { outputs: d.filter((x) => x.kind === 'audiooutput').length }))
        .catch(() => {});
    };
    md.addEventListener('devicechange', dev);
    stops.push(() => md.removeEventListener('devicechange', dev));
  }
  return () => stops.forEach((s) => s());
}

/** Once per window, after settings load: the watchers run while the switch is on. */
export function startDiagnostics(): void {
  let stop: (() => void) | null = null;
  $effect.root(() => {
    $effect(() => {
      const on = diagnosticsOn();
      if (on && !stop) stop = watch();
      else if (!on && stop) {
        stop();
        stop = null;
      }
    });
  });
}
