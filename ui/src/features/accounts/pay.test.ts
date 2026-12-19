import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { AccountView } from '../../ipc/bindings/AccountView';
import { payLeft, payLine, payUnlocked } from './pay.ts';

type Tok = AccountView['helix'];
const tok = (state: string): Tok => ({ state }) as unknown as Tok;
/** `helix`: the Twitch sign-in's state; only a usable one gives the `wallet` feature (Rust). */
const acc = (helix: string | null, gql: string | null) => ({
  features: (helix === 'valid' ? ['wallet'] : []) as AccountView['features'],
  gql: gql ? tok(gql) : null,
});

test('A1 payments and subs: the Twitch sign-in and the app window’s login', () => {
  assert.equal(payUnlocked(acc('valid', null), true), true);
  assert.equal(payUnlocked(acc('valid', 'valid'), false), false, 'no login in the window');
  assert.equal(payUnlocked(acc(null, 'valid'), true), false, 'no Twitch sign-in');
  assert.equal(payUnlocked(acc('invalid', null), true), false, 'ran out');
  assert.equal(payUnlocked(undefined, true), false);
});

test('A2 the Unlock runs the login first, then the extra features when missing', () => {
  assert.deepEqual(payLeft(acc('valid', 'valid'), true), []);
  assert.deepEqual(payLeft(acc('valid', 'valid'), false), ['login']);
  assert.deepEqual(payLeft(acc('valid', null), false), ['login', 'extra']);
  assert.deepEqual(payLeft(acc('invalid', 'valid'), true), ['login'], 'a Twitch sign-in that ran out signs in again in the window');
  assert.deepEqual(payLeft(acc('valid', 'invalid'), true), ['extra']);
  assert.deepEqual(payLeft(acc(null, null), false), ['login', 'extra']);
});

test('A1 the card line says what it unlocks and how', () => {
  assert.equal(payLine(acc('valid', null), true).text, 'Unlocked in the app');
  const locked = payLine(acc('valid', null), false);
  assert.equal(locked.tone, 'muted');
  assert.match(locked.text, /Wallet, subscriptions, Bits, gifting and payment methods/);
  assert.match(locked.text, /in the app/);
});
