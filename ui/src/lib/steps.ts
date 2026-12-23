// V118-26 The last things this page did, told to Rust as they happen: when the page hangs, the
// watchdog writes them to paint.log (windows/paint/steps.rs). Linux only, where a tester's page stops
// for good and nothing in it can say why. Kinds and counts, no names and no text. A kind goes at once,
// then at most every GAP_MS with how many were left out, so a busy chat costs a few calls a second.

/** batch: starts to apply a chat batch (events, lines the chat has). history: queued older lines go
 *  above (lines, chunks left). glide: new lines slide in (px). grown: a new line grew after it was
 *  drawn (px from the end). height: the chat list has another height (px, before). window: another
 *  number of lines is drawn (lines before). older: older lines or a jump's are drawn. away: a tab's
 *  chat went out of sight (1) or came back (0). shown: the page is shown (1) or hidden (0). emotes:
 *  a chat's emotes are read again. V118-44 The players: load: a new source (1 for sound only, 1 for
 *  live). playing: the first picture (ms since the load). gone: a player goes. stall: it stands still
 *  (ms still buffered). */
export type PageStep = 'batch' | 'history' | 'glide' | 'grown' | 'height' | 'window' | 'older' | 'away' | 'shown' | 'emotes' | 'load' | 'playing' | 'gone' | 'stall';

type Handler = { postMessage(line: string): void };
/** Set up by `sys/webview/linux.rs` on the app's own windows; elsewhere there is none. */
const handler = (): Handler | undefined =>
  (globalThis as { webkit?: { messageHandlers?: { steps?: Handler } } }).webkit?.messageHandlers?.steps;

export const GAP_MS = 250;

/** Which steps go out, by kind. Pure, for the test. */
export class StepGate {
  private told = new Map<PageStep, { at: number; skipped: number }>();

  /** How many of the kind were left out since the last one told, or `null`: leave this one out too. */
  take(kind: PageStep, now: number): number | null {
    const t = this.told.get(kind);
    if (t && now - t.at < GAP_MS) {
      t.skipped++;
      return null;
    }
    this.told.set(kind, { at: now, skipped: 0 });
    return t?.skipped ?? 0;
  }
}

const gate = new StepGate();
let main = false;

/** This page is the main window's. */
export function stepsOfMain(): void {
  main = true;
}

export function step(kind: PageStep, a = 0, b = 0): void {
  const to = handler();
  if (!to) return;
  const skipped = gate.take(kind, performance.now());
  if (skipped === null) return;
  to.postMessage(`${main ? 1 : 0} ${kind} ${Math.round(a) || 0} ${Math.round(b) || 0} ${skipped}`);
}
