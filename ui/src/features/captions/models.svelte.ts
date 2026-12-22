// Captions pass 7: the model downloads as Rust reports them (app/src/captions/jobs.rs), shared by
// every tile of this window. Nothing is listened to before a tile or Settings asks.

import { captionsIpc, type CaptionDownloads, type CaptionJob } from '../../ipc/captions';

let snap = $state.raw<CaptionDownloads>({ models: 0, jobs: [] });
let following = false;
const waiting = new Set<() => void>();

function take(next: CaptionDownloads) {
  const other = next.models !== snap.models;
  snap = next;
  if (other) for (const run of [...waiting]) run();
}

function follow() {
  if (following) return;
  following = true;
  captionsIpc
    .onDownloads(take)
    .then(() => captionsIpc.downloads())
    .then((s) => s.models >= snap.models && take(s))
    .catch(() => (following = false));
}

export const downloads = {
  get jobs(): CaptionJob[] {
    return snap.jobs;
  },
  /** Goes up when a model came or went. */
  get models(): number {
    return snap.models;
  },
};

/** Runs `run` whenever a model came or went. Returns the way out. */
export function onModels(run: () => void): () => void {
  follow();
  waiting.add(run);
  return () => void waiting.delete(run);
}
