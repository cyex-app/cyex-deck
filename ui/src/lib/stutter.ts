// V116-42 UI stutters for the debug report: long tasks and frame gaps over 100 ms, counted per
// window so the recording gets one line per 10 s at most, and none when nothing happened.

/** ms a task or a frame gap must take to count. */
export const STUTTER_MS = 100;
/** Stutters within one window: counts and the worst, or null when nothing happened. */
export class StutterWindow {
  private tasks = 0;
  private longest = 0;
  private gaps = 0;
  private worst = 0;

  task(ms: number): void {
    if (ms <= STUTTER_MS) return;
    this.tasks++;
    this.longest = Math.max(this.longest, ms);
  }

  gap(ms: number): void {
    if (ms <= STUTTER_MS) return;
    this.gaps++;
    this.worst = Math.max(this.worst, ms);
  }

  take(): { longTasks: number; longestMs: number; frameGaps: number; worstGapMs: number } | null {
    const out = this.tasks || this.gaps ? { longTasks: this.tasks, longestMs: Math.round(this.longest), frameGaps: this.gaps, worstGapMs: Math.round(this.worst) } : null;
    this.tasks = this.longest = this.gaps = this.worst = 0;
    return out;
  }
}

