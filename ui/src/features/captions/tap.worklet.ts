// Captions pass 2: the audio worklet of a caption tap. Mono, 16 kHz, PCM16, fixed frames from
// a pool the main thread hands back. No allocation and no blocking in `process`.
// Built as its own file (`?worker&url`): it loads from the app's origin under the CSP.

import { downmix, OUT_RATE, Packer, Resampler } from './resample.ts';

// AudioWorkletGlobalScope (not in lib.dom).
declare const sampleRate: number;
declare const currentTime: number;
declare class AudioWorkletProcessor {
  readonly port: MessagePort;
  constructor(options?: unknown);
}
declare function registerProcessor(name: string, ctor: new (options: { processorOptions: TapOptions }) => AudioWorkletProcessor): void;

export interface TapOptions {
  /** Samples per frame at 16 kHz. */
  frame: number;
  /** Buffers in the pool. */
  pool: number;
}

/** worklet -> main: one full frame. `end`: context time just after its last sample. */
export interface TapFrame {
  pcm: ArrayBuffer;
  end: number;
  dropped: number;
}

const BLOCK = 128;

class CaptionTap extends AudioWorkletProcessor {
  private readonly packer: Packer;
  private readonly resampler = new Resampler(sampleRate, OUT_RATE, BLOCK * 8);
  private readonly mono = new Float32Array(BLOCK * 8);
  private readonly out: Float32Array;
  private blockEnd = 0;
  private outCount = 0;
  private done = false;

  constructor(options: { processorOptions: TapOptions }) {
    super();
    const o = options.processorOptions;
    this.packer = new Packer(o.frame, o.pool);
    this.out = new Float32Array(this.resampler.maxOut(this.mono.length));
    this.port.onmessage = (e: MessageEvent<ArrayBuffer | 'stop'>) => {
      if (e.data === 'stop') this.done = true;
      else this.packer.give(new Int16Array(e.data));
    };
  }

  process(inputs: Float32Array[][]): boolean {
    // Stopped: false lets the node go (true would keep it running with no input).
    if (this.done) return false;
    const channels = inputs[0];
    // No input (track gone or not there yet): nothing to do, stay alive.
    if (!channels || channels.length === 0) return true;
    const n = downmix(channels, this.mono);
    this.blockEnd = currentTime + n / sampleRate;
    this.outCount = this.resampler.process(this.mono, n, this.out);
    this.packer.push(this.out, this.outCount, this.post);
    return true;
  }

  private readonly post = (frame: Int16Array, end: number): void => {
    // Samples of this block after the frame's last one, in seconds.
    const after = (this.outCount - end) / OUT_RATE;
    const msg: TapFrame = { pcm: frame.buffer as ArrayBuffer, end: this.blockEnd - after, dropped: this.packer.dropped };
    this.port.postMessage(msg, [frame.buffer]);
  };
}

registerProcessor('cyex-caption-tap', CaptionTap);
