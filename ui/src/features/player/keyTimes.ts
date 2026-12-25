// V118-104 Linux: WebKitGTK (seen in 2.52.6) never ends an append whose key frame is shown at or after
// the end of the piece it came in: `updateend` doesn't come, hls.js waits for it, and the picture
// stands until the watchdog reopens the stream (Mint tester, 2026/12/25: nine times in seven minutes,
// 15 s each). With low latency a segment's first piece often holds only two pictures, 32 to 34 ms, and
// with B-frames its key frame is shown 33 or 34 ms after decoding: whole milliseconds from the
// broadcaster decide on which side it falls, so any channel hung now and then. The last picture of
// such a piece gets the ticks that lack (1 or 2 ms); no decode or shown time changes, nor a length.
// Measured with the pieces that hung (they do it every time in a bare MediaSource): only the piece's
// own length and the key frame's delay count, once the stream is past its first seconds.

const TYPE = (s: string): number => [...s].reduce((n, c) => n * 256 + c.charCodeAt(0), 0);
const MOOF = TYPE('moof');
const TRAF = TYPE('traf');
const TRUN = TYPE('trun');
/** trun: every sample says its duration, size, flags and shown-after. hls.js writes them all. */
const ALL = 0xf00;
/** Sample flags: not a key frame. */
const NOT_KEY = 0x10000;
/** Ticks (90 kHz) a piece lasts past its key frame's shown time, 1 ms: with 1 tick the engine's own
 *  rounding ate it and it hung, 10 were enough. */
const PAST = 90;

/** Calls `f` for each box of `type` between `from` and `to`, with where its content starts and ends. */
function each(v: DataView, from: number, to: number, type: number, f: (start: number, end: number) => void): void {
  for (let at = from; at + 8 <= to; ) {
    const size = v.getUint32(at);
    // 0 (to the end) and 1 (64 bit) don't come in these boxes; anything else is broken.
    if (size < 8 || at + size > to) return;
    if (v.getUint32(at + 4) === type) f(at + 8, at + size);
    at += size;
  }
}

/** Lengthens the last picture of `d` (an fMP4 media segment or a piece of one) in place where a key
 *  frame would be shown past the end; how many pieces it changed. */
export function keyTimes(d: Uint8Array): number {
  const v = new DataView(d.buffer, d.byteOffset, d.length);
  let changed = 0;
  each(v, 0, d.length, MOOF, (a, b) =>
    each(v, a, b, TRAF, (a, b) =>
      each(v, a, b, TRUN, (a, b) => {
        if (a + 8 > b) return;
        const flags = v.getUint32(a) & 0xffffff;
        if ((flags & ALL) !== ALL) return;
        const count = v.getUint32(a + 4);
        const first = a + 8 + (flags & 1 ? 4 : 0) + (flags & 4 ? 4 : 0);
        if (!count || first + count * 16 > b) return;
        let end = 0;
        let shown = -1;
        for (let at = first; at < first + count * 16; at += 16) {
          if (!(v.getUint32(at + 8) & NOT_KEY)) shown = Math.max(shown, end + v.getInt32(at + 12));
          end += v.getUint32(at);
        }
        if (shown < 0 || shown + PAST <= end) return;
        const last = first + (count - 1) * 16;
        v.setUint32(last, v.getUint32(last) + shown + PAST - end);
        changed++;
      }),
    ),
  );
  return changed;
}
