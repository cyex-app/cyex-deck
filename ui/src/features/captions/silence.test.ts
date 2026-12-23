import assert from 'node:assert/strict';
import { test } from 'node:test';

import { notice } from './captionText.ts';
import { NO_AUDIO_S, SilenceWatch } from './silence.ts';

const pcm = (amp: number) => Int16Array.from({ length: 2_400 }, (_, i) => (i % 2 ? amp : -amp));

// N1 (pass 4): only a broken capture is "no audio"; quiet streams stay listening.
test('N1 digital silence or no frames while playing -> noAudio; quiet audio never', () => {
  const seen: boolean[] = [];
  const w = new SilenceWatch((v) => seen.push(v));
  let t = 0;
  // 10 s of digital silence (<= 2 LSB), frames every 0.15 s.
  for (; t <= NO_AUDIO_S + 0.2; t += 0.15) w.frame(pcm(2), t);
  assert.deepEqual(seen, [true]);
  // Audio back: listening again.
  w.frame(pcm(500), t);
  assert.deepEqual(seen, [true, false]);

  // 60 s of quiet, non-zero audio (-60 dBFS is about 33 LSB): never noAudio.
  const quiet: boolean[] = [];
  const q = new SilenceWatch((v) => quiet.push(v));
  for (let s = 0; s < 60; s += 0.15) {
    q.frame(pcm(33), s);
    q.tick(s, true);
  }
  assert.deepEqual(quiet, []);

  // No frames at all for 10 s while playing (no audio track): noAudio.
  const none: boolean[] = [];
  const n = new SilenceWatch((v) => none.push(v));
  n.tick(0, true);
  n.tick(NO_AUDIO_S - 0.5, true);
  assert.deepEqual(none, []);
  n.tick(NO_AUDIO_S + 0.1, true);
  assert.deepEqual(none, [true]);
  n.frame(pcm(400), NO_AUDIO_S + 1);
  assert.deepEqual(none, [true, false]);

  // Paused time never counts: 30 s paused with no frames, then 5 s of silence.
  const paused: boolean[] = [];
  const p = new SilenceWatch((v) => paused.push(v));
  p.tick(0, true);
  for (let s = 0; s < 30; s += 1) p.tick(s, false);
  for (let s = 30; s < 35; s += 0.15) {
    p.frame(pcm(0), s);
    p.tick(s, true);
  }
  assert.deepEqual(paused, []);
});

// N1b (pass 4): "no audio" is said on the picture, nothing else is.
test('N1b only noAudio puts a line on the picture', () => {
  assert.equal(notice({ state: 'unavailable', reason: 'noAudio' }), 'No audio to caption');
  for (const reason of ['noModel', 'unsupportedLanguage', 'failed'] as const) {
    assert.equal(notice({ state: 'unavailable', reason }), '');
  }
  assert.equal(notice({ state: 'starting' }), '');
  assert.equal(notice({ state: 'off' }), '');
});
