// rd-1 How the focused element got focus: by the keyboard or by a pointer. `:focus-visible`
// can't tell: Chromium makes a clicked element focus-visible on the first key press.

export class FocusOrigin {
  private last: 'key' | 'pointer' = 'key';
  /** Weak: a focused field of a window that closed since can still be freed. */
  private el: WeakRef<object> | null = null;
  private origin: 'key' | 'pointer' = 'key';

  pointer(): void {
    this.last = 'pointer';
  }

  key(): void {
    this.last = 'key';
  }

  /** A focusin: it came from the last input (a programmatic focus after a key counts as a key's). */
  focus(el: unknown): void {
    this.el = typeof el === 'object' && el !== null ? new WeakRef(el) : null;
    this.origin = this.last;
  }

  /** True when `el` is focused and the keyboard put focus there. */
  byKey(el: unknown): boolean {
    return el != null && el === this.el?.deref() && this.origin === 'key';
  }
}

export const focusOrigin = new FocusOrigin();

if (typeof document !== 'undefined') {
  document.addEventListener('pointerdown', () => focusOrigin.pointer(), true);
  document.addEventListener('keydown', () => focusOrigin.key(), true);
  document.addEventListener('focusin', (e) => focusOrigin.focus(e.target), true);
}

/** Whether the keyboard put focus on `el`. */
export const keyFocused = (el: unknown): boolean => focusOrigin.byKey(el);
