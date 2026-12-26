import assert from 'node:assert/strict';
import { test } from 'node:test';

import { GIVE_UP_TRIES, GREW_MS, isStuck, loaderFacts, rung, STUCK_AGAIN_MS, STUCK_AHEAD_S, STUCK_MS, stallLine, stallReason, type StallFacts } from './stallLadder.ts';

test('L159 a jump to live first, then reopens', () => {
  assert.equal(rung(0, null), 'seek');
  assert.equal(rung(0, 60_000), 'seek');
  for (let t = 1; t < GIVE_UP_TRIES; t++) assert.equal(rung(t, 60_000), 'reopen');
});

test('L159 gives up only while the stream goes on without the player', () => {
  assert.equal(rung(GIVE_UP_TRIES, GREW_MS + 1), 'giveup');
  assert.equal(rung(GIVE_UP_TRIES + 3, 120_000), 'giveup');
  // The playlist stands still: Twitch's side stopped, keep trying.
  assert.equal(rung(GIVE_UP_TRIES, 4000), 'reopen');
  assert.equal(rung(20, GREW_MS), 'reopen');
  // Unknown: never gives up (the old behaviour).
  assert.equal(rung(50, null), 'reopen');
});

test('V118-112 a picture that stands with seconds loaded is stuck, one that waits for them is not', () => {
  assert.equal(isStuck(STUCK_MS, 8.6, null), true);
  assert.equal(isStuck(STUCK_MS - 1, 8.6, null), false);
  assert.equal(isStuck(9000, STUCK_AHEAD_S - 0.1, null), false);
  // Not over and over: the watchdog's own steps go on.
  assert.equal(isStuck(STUCK_MS, 8.6, STUCK_AGAIN_MS - 1), false);
  assert.equal(isStuck(STUCK_MS, 8.6, STUCK_AGAIN_MS), true);
});

const facts: StallFacts = {
  step: 'reopen',
  tries: 2,
  readyState: 1,
  networkState: 2,
  pos: 12.345,
  ahead: 0,
  grew: 21_400,
  error: null,
  hls: '',
  level: '1080p60 avc1.64002A',
  dropped: { dropped: 3, total: 900 },
  lowLatency: true,
};

test('L159 the log line holds what a report needs', () => {
  assert.equal(
    stallLine(facts),
    'stall reopen try=2 ready=1 net=2 pos=12.3 buffered=0.0s playlist+21s level=1080p60 avc1.64002A ll=on dropped=3/900',
  );
  const line = stallLine({ ...facts, step: 'giveup', grew: null, dropped: null, error: { code: 3, message: 'Internal data stream error' }, hls: 'bufferStalledError' });
  assert.equal(line, 'stall giveup try=2 ready=1 net=2 pos=12.3 buffered=0.0s playlist+? level=1080p60 avc1.64002A ll=on error=decode:Internal data stream error hls=bufferStalledError');
  assert.ok(stallLine({ ...facts, hls: 'x'.repeat(2000) }).length <= 600);
});

test('V118-63 the log line says what hls.js was doing', () => {
  const buffer = (updating: boolean) => ({ buffer: { updating } });
  const hls = {
    streamController: { state: 'FRAG_LOADING', fragCurrent: { sn: 412, cc: 2, stats: { loaded: 65_536, total: 0, loading: { start: 1000, first: 1100, end: 0 } } } },
    bufferController: { tracks: { audio: buffer(false), video: buffer(true) } },
  };
  assert.equal(loaderFacts(hls, 13_000), 'FRAG_LOADING sn=412 cc=2 kb=64 fb=100 age=12.0s busy=video');
  // hls.js's insides changed, or nothing there: no error, no guess.
  assert.equal(loaderFacts({}, 0), '?');
  assert.equal(loaderFacts(null, 0), '?');
  assert.equal(loaderFacts({ streamController: { state: 'IDLE', fragCurrent: null }, bufferController: {} }, 0), 'IDLE');
  assert.match(stallLine({ ...facts, loader: 'IDLE' }), / ll=on dropped=3\/900 loader=IDLE$/);
});

test('L159 reasons in plain words', () => {
  assert.equal(stallReason({ code: 3, message: 'Internal data stream error' }, 4, 0), 'The decoder failed: Internal data stream error');
  assert.equal(stallReason({ code: 4, message: '' }, 0, 0), 'The decoder failed.');
  assert.equal(stallReason(null, 1, 8), 'No picture came from the video decoder.');
  // Nothing buffered (segments didn't come; WSL run with segments blocked).
  assert.equal(stallReason(null, 0, 0), 'No video arrived, though the stream went on.');
  assert.equal(stallReason({ code: 2, message: 'x' }, 4, 3), 'The picture stopped while the stream went on.');
});
