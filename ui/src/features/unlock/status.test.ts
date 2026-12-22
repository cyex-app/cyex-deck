import assert from 'node:assert/strict';
import { test } from 'node:test';

import { doneLead, sevenTvNote, statusOf } from './status.ts';
import { PAY_NOTES } from '../accounts/pay.ts';

test('7TV says where its window is', () => {
  assert.equal(statusOf('seventv', 'running').lead, 'Opening the 7TV window…');
  assert.equal(statusOf('seventv', 'running', { stage: 'window' }).lead, 'Finish signing in in the 7TV window.');
  assert.equal(statusOf('seventv', 'running', { stage: 'hidden' }).lead, 'Connecting to 7TV…');
  assert.equal(statusOf('seventv', 'running', { stage: 'connecting' }).detail, 'Checking it’s your Twitch account.');
  assert.equal(statusOf('seventv', 'done').lead, '7TV is connected.');
});

test('a failure says why, else that the window closed', () => {
  assert.equal(statusOf('seventv', 'failed').detail, 'The 7TV window closed before it finished.');
  assert.equal(statusOf('seventv', 'failed', { note: 'Nope.' }).detail, 'Nope.');
  assert.equal(statusOf('twitch', 'failed').detail, 'The sign-in didn’t finish.');
});

test('Twitch shows its code while it waits', () => {
  assert.equal(statusOf('twitch', 'running', { code: 'ABCD1234' }).lead, 'Approve ABCD1234 in the Twitch window.');
  assert.equal(statusOf('twitch', 'running', { opened: true }).lead, 'Sign in to Twitch in the app window.');
  assert.equal(statusOf('twitch', 'running').lead, 'Opening Twitch…');
});

test('A4 payments and subs: one sign-in in the app, then an Authorize click', () => {
  assert.equal(statusOf('twitch', 'running', { opened: true, phase: 'login' }).detail, 'Once. It stays signed in for payments and subs.');
  const extra = statusOf('twitch', 'running', { code: 'ABCD1234', phase: 'extra' });
  assert.equal(extra.lead, 'Click Authorize in the Twitch window.');
  assert.match(extra.detail, /ABCD1234/);
  assert.match(extra.detail, /No password/);
  assert.equal(statusOf('twitch', 'done').lead, 'Payments and subs are unlocked.');
  assert.equal(statusOf('twitch', 'failed').lead, 'Couldn’t unlock payments and subs.');
  const half = statusOf('twitch', 'failed', { note: PAY_NOTES.extra });
  assert.equal(half.lead, 'Payments and subs are unlocked.');
  assert.match(half.detail, /Extra Twitch features weren’t authorized/);
});

test('7TV’s answer becomes the note', () => {
  assert.equal(sevenTvNote({ type: 'done' }, 'Nora'), null);
  assert.equal(sevenTvNote({ type: 'otherAccount' }, 'Nora'), 'That’s a different Twitch account than Nora.');
  assert.equal(sevenTvNote({ type: 'cancelled' }, 'Nora'), '');
  assert.match(sevenTvNote({ type: 'failed' }, 'Nora') ?? '', /^Couldn’t reach 7TV/);
});

test('the end line', () => {
  assert.equal(doneLead(['seventv']), '7TV is connected.');
  assert.equal(doneLead(['twitch', 'seventv']), 'All set.');
});
