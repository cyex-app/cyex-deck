import assert from 'node:assert/strict';
import { test } from 'node:test';

import { STALL_LOG_MAX, StallLog, stallLine } from './stallLog.ts';

const start = { at: 10_000, buf: 0.123, rate: 0.95, margin: 0.6, endSn: 460 };
const end = { at: 12_400, endSn: 462, quality: '720p60', live: 4.46, visible: true };

test('V116-40 a stall over 300 ms is one line of numbers', () => {
  const log = new StallLog();
  for (const sn of [457, 458, 459, 460]) log.frag({ sn, ttfb: 120.4, load: sn === 460 ? 5378 : 2000 });
  log.begin(start);
  const line = log.end(end, [
    { at: 6_000, dur: 900 },
    { at: 7_500, dur: 120 },
    { at: 11_000, dur: 60 },
  ]);
  assert.equal(
    line,
    'ms=2400 buf=0.12 rate=0.95 margin=0.60 q=720p60 live=4.5 frags=458:120/2000,459:120/2000,460:120/5378 pl=adv lt=2/120 vis=v',
  );
});

test('V116-40 short stalls, none under way and seeks write nothing', () => {
  const log = new StallLog();
  log.begin(start);
  assert.equal(log.end({ ...end, at: start.at + 299 }, []), null, 'under 300 ms');
  assert.equal(log.end(end, []), null, 'none under way');
  log.begin(start);
  log.cancel();
  assert.equal(log.open, false);
  assert.equal(log.end(end, []), null, 'a seek or pause cancelled it');
});

test('V118-52 a stop that ends in a skip or a try of our own is still a stall', () => {
  const log = new StallLog();
  // hls.js skips a gap: it says so, then the video's `seeking` comes.
  log.begin(start);
  log.skipped(12_300);
  log.seek(12_310, false);
  assert.match(log.end(end, [])!, /^ms=2400 /);
  // The stall watchdog's jump to live or new source.
  log.begin(start);
  log.seek(20_000, true);
  assert.match(log.end({ ...end, at: 24_300 }, [])!, /^ms=14300 /);
  // Anyone else's seek, also one a while after a skip.
  log.begin(start);
  log.seek(12_310 + 1000, false);
  assert.equal(log.end(end, []), null);
});

test('V116-40 a second waiting keeps the first start', () => {
  const log = new StallLog();
  log.begin(start);
  log.begin({ ...start, at: 11_000, buf: 0 });
  assert.match(log.end(end, [])!, /^ms=2400 buf=0\.12 /);
});

test('V116-40 playlist held, unknown values, hidden window', () => {
  const line = stallLine({ ...start, endSn: 460, buf: Number.NaN }, { ...end, endSn: 460, live: null, visible: false }, [], []);
  assert.equal(line, 'ms=2400 buf=? rate=0.95 margin=0.60 q=720p60 live=? frags=- pl=held lt=0/0 vis=h');
  assert.match(stallLine({ ...start, endSn: null }, end, [], []), / pl=\? /);
});

test('V116-40 nothing but numbers and a level name gets in', () => {
  const line = stallLine(start, { ...end, quality: 'https://video-edge.example/abc?token=xyz/720p' }, [], []);
  assert.doesNotMatch(line, /:\/\/|token|xyz/);
  const q = / q=(\S+) /.exec(line)![1];
  assert.match(q, /^[A-Za-z0-9.]{1,12}$/, 'no slash, colon, ? or = from a level name');
});

test('V116-40 one player writes at most STALL_LOG_MAX lines', () => {
  const log = new StallLog();
  let n = 0;
  for (let i = 0; i < STALL_LOG_MAX + 20; i++) {
    log.begin({ ...start, at: i * 10_000 });
    if (log.end({ ...end, at: i * 10_000 + 1000 }, [])) n += 1;
  }
  assert.equal(n, STALL_LOG_MAX);
});
