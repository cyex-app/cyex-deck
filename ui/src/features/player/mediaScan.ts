// V118-17 WebKitGTK starts GStreamer in the page's main thread at the first source, and without
// an up-to-date plugin registry that scans every plugin: the page stood still for up to 16 s.
// The app scans beside its start (`sys::media::scan_ahead`); the first source waits for it here,
// so the page and its chats stay usable meanwhile.

/** Asks once whether the scan is done. `wait()` gives a promise until then, `undefined` after. */
export function scanGate(ask: () => Promise<void>): { wait(): Promise<void> | undefined } {
  let done = false;
  let asked: Promise<void> | undefined;
  return {
    wait() {
      if (done) return undefined;
      // No answer is no reason to keep the video back.
      asked ??= ask()
        .catch(() => {})
        .then(() => void (done = true));
      return asked;
    },
  };
}
