import assert from 'node:assert/strict';
import { test } from 'node:test';

import { channelsText, dropPercent, endStamp, inScope, needText, progressText, safeLink } from './drops.ts';

test('V114-23 end stamps are yyyy/mm/dd hh:mm, blank when unknown', () => {
  assert.equal(endStamp(0), '');
  assert.match(endStamp(1_800_000_000), /^\d{4}\/\d{2}\/\d{2} \d{2}:\d{2}$/);
});

test('V114-23 required time reads in minutes and hours', () => {
  assert.equal(needText(45), '45 min');
  assert.equal(needText(60), '1 h');
  assert.equal(needText(150), '2 h 30 min');
  assert.equal(needText(0, 2), '2 subs');
  assert.equal(needText(0, 1), '1 sub');
  assert.equal(needText(0), '');
  assert.equal(needText(1200), '20 h');
});

test('V114-23 progress is capped and grouped with dots', () => {
  assert.equal(progressText(5, 60), '5/60 min');
  assert.equal(progressText(2000, 1500), '1.500/1.500 min');
  assert.equal(dropPercent(30, 60), 50);
  assert.equal(dropPercent(90, 60), 100);
  assert.equal(dropPercent(5, 0), 0);
});

test('V114-23 channels say any channel or list a few', () => {
  assert.equal(channelsText({ channels: [], moreChannels: 0 }), 'Any channel');
  assert.equal(channelsText({ channels: ['a', 'b'], moreChannels: 0 }), 'a, b');
  assert.equal(channelsText({ channels: ['a', 'b'], moreChannels: 3 }), 'a, b +3');
});

test('V114-23 my games keeps the marked ones, all keeps everything', () => {
  const list = [{ mine: true }, { mine: false }, { mine: true }];
  assert.equal(inScope(list, 'mine').length, 2);
  assert.equal(inScope(list, 'all').length, 3);
});

test('V114-23 only https links open', () => {
  assert.equal(safeLink('https://www.twitch.tv/x'), 'https://www.twitch.tv/x');
  assert.equal(safeLink('http://x'), null);
  assert.equal(safeLink('javascript:alert(1)'), null);
  assert.equal(safeLink(null), null);
});
