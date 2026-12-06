import assert from 'node:assert/strict';
import { test } from 'node:test';

import { alertKey, anniversaryText, countdownLeft, hiddenUntilStream, resubLater, resubSkips, shareText, showsAlert, streakLabel, withSkip } from './resubAlert.ts';

const store = new Map<string, string>();
Object.assign(globalThis, {
  localStorage: {
    getItem: (k: string) => store.get(k) ?? null,
    setItem: (k: string, v: string) => void store.set(k, v),
  },
});

test('V113-07 banner words', () => {
  assert.equal(anniversaryText(24, false), 'It’s your 24-month sub anniversary!');
  assert.equal(anniversaryText(3, true), 'It’s your 3-month gift sub anniversary!');
  assert.equal(anniversaryText(1200, false, () => '1.200'), 'It’s your 1.200-month sub anniversary!');
  assert.equal(shareText('Chan', 24), 'Let Chan know you’ve been subbed for 24 months.');
  assert.equal(shareText('Chan', 1), 'Let Chan know you’ve been subbed for 1 month.');
  assert.equal(streakLabel(12), 'Show my 12-month streak in the message');
});

test('V113-07 skip hides one token; the next token shows again', () => {
  assert.equal(showsAlert('t1', null, false), true);
  assert.equal(showsAlert(null, null, false), false);
  assert.equal(showsAlert('t1', 't1', false), false, 'skipped this month');
  assert.equal(showsAlert('t2', 't1', false), true, 'a new month brings it back');
  assert.equal(showsAlert('t1', null, true), false, 'hidden until the next visit');
});

test('V113-07 skips are per account and channel, one each, capped', () => {
  assert.equal(alertKey('1', 'Chan'), '1:chan');
  let l = withSkip([], '1:a', 't1');
  l = withSkip(l, '1:b', 't2');
  l = withSkip(l, '1:a', 't3');
  assert.deepEqual(l, [
    ['1:b', 't2'],
    ['1:a', 't3'],
  ]);
  assert.deepEqual(withSkip(l, '2:a', 't4', 2), [
    ['1:a', 't3'],
    ['2:a', 't4'],
  ]);
});

test('V113-07 skips are kept on disk and bad data is ignored', () => {
  resubSkips.set(alertKey('1', 'Chan'), 'tok');
  assert.equal(resubSkips.get('1:chan'), 'tok');
  assert.equal(resubSkips.get('2:chan'), null);
  store.set('cyex.resubSkips', '{"x":1}');
  assert.equal(resubSkips.get('1:chan'), null);
  store.set('cyex.resubSkips', 'not json');
  assert.equal(resubSkips.get('1:chan'), null);
  store.set('cyex.resubSkips', '[["1:chan", 5], ["1:chan", "ok"]]');
  assert.equal(resubSkips.get('1:chan'), 'ok');
});

test('V113-10 hidden until a stream starts after it was hidden', () => {
  const at = Date.parse('2026-12-06T10:00:00Z');
  assert.equal(hiddenUntilStream(null, null), false, 'never hidden');
  assert.equal(hiddenUntilStream(at, null), true, 'offline: stays hidden');
  assert.equal(hiddenUntilStream(at, '2026-12-06T08:00:00Z'), true, 'same stream as when hidden');
  assert.equal(hiddenUntilStream(at, '2026-12-06T12:00:00Z'), false, 'a new stream brings it back');
  assert.equal(hiddenUntilStream(at, 'nonsense'), true);
});

test('V113-10 the hide time is kept per chat', () => {
  resubLater.set('1:chan', 1234);
  assert.equal(resubLater.get('1:chan'), 1234);
  assert.equal(resubLater.get('1:other'), null);
});

test('V113-10 countdown fill', () => {
  assert.equal(countdownLeft(0, 1000), 1);
  assert.equal(countdownLeft(250, 1000), 0.75);
  assert.equal(countdownLeft(5000, 1000), 0);
  assert.equal(countdownLeft(-5, 1000), 1);
});
