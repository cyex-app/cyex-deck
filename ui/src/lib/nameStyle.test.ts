import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { NameStyle } from '../ipc/bindings/NameStyle';
import { styledName, styledText } from './nameStyle.ts';

const lols = { login: 'lolspers', display: '私はアホです' };
const lipton = { login: 'liptongod', display: 'LiptonGod' };
const noDisplay = { login: 'foo', display: '' };
const noLogin = { login: '', display: 'Foo' };

const modes: Record<NameStyle, [string, string]> = {
  username: ['lolspers', 'LiptonGod'],
  usernameDisplay: ['lolspers (私はアホです)', 'LiptonGod'],
  display: ['私はアホです', 'LiptonGod'],
  displayLogin: ['私はアホです (lolspers)', 'LiptonGod'],
};

for (const [style, [a, b]] of Object.entries(modes) as [NameStyle, [string, string]][]) {
  test(`${style}: different name and case-only name`, () => {
    assert.equal(styledText(lols, style), a);
    assert.equal(styledText(lipton, style), b);
  });
  test(`${style}: empty display shows the login`, () => {
    assert.deepEqual(styledName(noDisplay, style), { name: 'foo' });
  });
  test(`${style}: empty login shows the display name`, () => {
    assert.deepEqual(styledName(noLogin, style), { name: 'Foo' });
  });
}

test('the bracket part comes apart for dimming', () => {
  assert.deepEqual(styledName(lols, 'usernameDisplay'), { name: 'lolspers', extra: '私はアホです' });
  assert.deepEqual(styledName(lols, 'displayLogin'), { name: '私はアホです', extra: 'lolspers' });
  assert.deepEqual(styledName(lols, 'username'), { name: 'lolspers' });
});
