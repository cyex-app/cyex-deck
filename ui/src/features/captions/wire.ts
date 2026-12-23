// Captions pass 2: one `caption_audio` body (layout in app/src/captions/frame.rs).

const MAGIC = [0x43, 0x43, 0x41, 0x31]; // "CCA1", with AAC "CCA2"
export const HEADER = 32;

export interface FrameHeader {
  session: number;
  generation: number;
  sequence: number;
  /** Media time of the first sample, s. */
  start: number;
}

/** `count` is samples for PCM and bytes for AAC. */
function head(h: FrameHeader, bytes: number, count: number): { body: Uint8Array; d: DataView } {
  const body = new Uint8Array(HEADER + bytes);
  const d = new DataView(body.buffer);
  body.set(MAGIC);
  d.setUint32(4, h.session, true);
  d.setUint32(8, h.generation, true);
  d.setUint32(12, h.sequence >>> 0, true);
  d.setFloat64(16, Number.isFinite(h.start) && h.start > 0 ? h.start : 0, true);
  d.setUint32(24, count, true);
  return { body, d };
}

export function frame(h: FrameHeader, pcm: Int16Array): Uint8Array {
  const { body, d } = head(h, pcm.length * 2, pcm.length);
  for (let i = 0; i < pcm.length; i++) d.setInt16(HEADER + i * 2, pcm[i], true);
  return body;
}

/** The same with whole ADTS frames (Linux): the worker decodes them. */
export function frameAac(h: FrameHeader, adts: Uint8Array): Uint8Array {
  const { body } = head(h, adts.length, adts.length);
  body[3] = 0x32;
  body.set(adts, HEADER);
  return body;
}
