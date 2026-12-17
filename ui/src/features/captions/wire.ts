// Captions pass 2: one `caption_audio` body (layout in app/src/captions/frame.rs).

const MAGIC = [0x43, 0x43, 0x41, 0x31]; // "CCA1"
export const HEADER = 32;

export interface FrameHeader {
  session: number;
  generation: number;
  sequence: number;
  /** Media time of the first sample, s. */
  start: number;
}

export function frame(h: FrameHeader, pcm: Int16Array): Uint8Array {
  const body = new Uint8Array(HEADER + pcm.length * 2);
  const d = new DataView(body.buffer);
  body.set(MAGIC);
  d.setUint32(4, h.session, true);
  d.setUint32(8, h.generation, true);
  d.setUint32(12, h.sequence >>> 0, true);
  d.setFloat64(16, Number.isFinite(h.start) && h.start > 0 ? h.start : 0, true);
  d.setUint32(24, pcm.length, true);
  d.setUint32(28, 0, true);
  for (let i = 0; i < pcm.length; i++) d.setInt16(HEADER + i * 2, pcm[i], true);
  return body;
}
