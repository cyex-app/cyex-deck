// V118-P2 Stream bytes freed as soon as they're used. Every segment passes through the page
// several times (the demuxer's moof and mdat, both joined for the append), and each copy sat
// there until the next garbage collection. V8 counts them: six streams ran a full collection of
// the whole page (chat and all) about every two seconds, 20 to 30 ms of CPU a second.
// `ArrayBuffer.transfer` lets go of the bytes at once, so they add up to nothing.

/** Smaller buffers aren't worth a call. */
export const SPENT_MIN = 1024;

type Movable = ArrayBuffer & { transfer?: (length?: number) => ArrayBuffer };

/** Lets go of `d`'s bytes; only when `d` is all of its buffer (a view into a bigger one may have
 *  neighbours in use). True when it did. */
export function free(d: Uint8Array | undefined | null): boolean {
  if (!d || d.byteLength < SPENT_MIN || d.byteOffset !== 0) return false;
  const b = d.buffer as Movable;
  if (b.byteLength !== d.byteLength || typeof b.transfer !== 'function') return false;
  b.transfer(0);
  return true;
}

/** Media data: starts with a moof. hls.js keeps init segments (ftyp) for the next append. */
export function isMedia(d: Uint8Array): boolean {
  return d.length > 8 && d[4] === 0x6d && d[5] === 0x6f && d[6] === 0x6f && d[7] === 0x66;
}

interface Appending {
  type: string;
  data: Uint8Array;
  chunkMeta: object;
}
/** The part of an hls.js instance this needs. */
export interface Bus {
  on(event: string, f: (event: string, data: never) => void): void;
}

/** Frees what went into the source buffer once its append is done. An append that failed never
 *  says so here: its bytes go with the next collection, as before. */
export function freeAppended(hls: Bus, events: { appending: string; appended: string }): void {
  // One chunk may append twice per track (its init first), done in order.
  const open = new WeakMap<object, Map<string, Uint8Array[]>>();
  hls.on(events.appending, ((_: string, d: Appending) => {
    let byType = open.get(d.chunkMeta);
    if (!byType) open.set(d.chunkMeta, (byType = new Map()));
    const list = byType.get(d.type);
    if (list) list.push(d.data);
    else byType.set(d.type, [d.data]);
  }) as never);
  hls.on(events.appended, ((_: string, d: Omit<Appending, 'data'>) => {
    const done = open.get(d.chunkMeta)?.get(d.type)?.shift();
    if (done && isMedia(done)) free(done);
  }) as never);
}

interface Track {
  data1?: Uint8Array;
  data2?: Uint8Array;
}
interface Result {
  remuxResult?: { video?: Track; audio?: Track };
}

/** Frees a chunk's moof and mdat once hls.js has joined them for the append (it copies when
 *  there are two; one alone is what gets appended and stays). `transmuxer`: hls.js's TransmuxerInterface. */
export function freeParts(transmuxer: object): void {
  const t = transmuxer as { onTransmuxComplete?: (r: Result) => void };
  const done = t.onTransmuxComplete;
  if (typeof done !== 'function') return;
  t.onTransmuxComplete = (r) => {
    done(r);
    for (const track of [r.remuxResult?.video, r.remuxResult?.audio]) {
      if (!track?.data1 || !track.data2) continue;
      free(track.data1);
      free(track.data2);
    }
  };
}

type Progress = (stats: object, context: object, data: ArrayBuffer, response: Response) => void;

/** hls.js's fetch loader reading a body in pieces of at least `min` bytes (its
 *  `loadProgressively`, 1.7.3), step for step, but the network's own small chunks go as soon as
 *  they are joined. */
export async function readPieces(response: Response, stats: { loaded: number }, context: object, min = 0, onProgress: Progress): Promise<ArrayBuffer> {
  const reader = response.body!.getReader();
  let held: Uint8Array[] = [];
  let bytes = 0;
  const join = (): ArrayBuffer => {
    let out = held[0];
    if (held.length > 1) {
      out = new Uint8Array(bytes);
      let at = 0;
      for (const c of held) {
        out.set(c, at);
        at += c.length;
        free(c);
      }
    }
    held = [];
    bytes = 0;
    return out.buffer as ArrayBuffer;
  };
  try {
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      stats.loaded += value.length;
      held.push(value);
      bytes += value.length;
      if (bytes >= min) onProgress(stats, context, join(), response);
    }
    if (bytes) onProgress(stats, context, join(), response);
    return new ArrayBuffer(0);
  } catch {
    // Aborted: hls.js rejects without a reason here.
    return Promise.reject();
  }
}

/** Has an hls.js fetch loader read its body with `readPieces`; false for another kind. */
export function readFreed(loader: object): boolean {
  const l = loader as { loadProgressively?: unknown };
  if (typeof l.loadProgressively !== 'function') return false;
  l.loadProgressively = readPieces;
  return true;
}
