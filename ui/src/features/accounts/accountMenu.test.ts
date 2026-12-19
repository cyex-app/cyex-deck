import assert from 'node:assert/strict';
import { test } from 'node:test';

import { type MenuEntry, menuProblems } from '../../components/menuItems.ts';
import { accountRows } from './accountMenu.ts';

const noop = () => {};
const rows = (walletLock: 'pay' | null) =>
  accountRows({ walletLock, ask: noop, onmanage: noop, onsubs: noop, bits: noop, wallet: noop, ondashboard: noop, oncosmetics: noop, oncyex: noop });
const names = (l: MenuEntry[]): string[] => l.map((e) => (e === 'separator' ? '-' : e.items ? `${e.label}>${names(e.items).join(',')}` : e.lock ? `${e.label}!` : e.label));

test('V110-N4 account menu: Twitch pages sit in one submenu', () => {
  assert.deepEqual(names(rows(null)), [
    'Manage accounts',
    '-',
    'Creator dashboard',
    'Twitch>Subscriptions,Get Bits,Payment methods',
    '-',
    '7TV paint and badge',
    'cyex cosmetics',
  ]);
  assert.deepEqual(menuProblems(rows(null)), ['label "cyex cosmetics"']);
});

test('V110-N4 account menu: locked, the Twitch row carries the lock and no greyed rows show', () => {
  const list = rows('pay');
  assert.deepEqual(names(list).slice(2, 4), ['Creator dashboard', 'Twitch!']);
  const t = list[3];
  // A5 The flag says "Payments and subs" and leads to the Unlock.
  assert.ok(t !== 'separator' && t.lock === 'pay' && !t.items && t.unlock);
});
