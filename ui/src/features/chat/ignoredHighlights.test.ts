import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

import { NAME_DEF, nameSample } from '../../components/menus/defs/name.ts';
import { resolveMenu } from '../../components/menus/resolve.ts';
import { isIgnored, withIgnored, withoutIgnored } from './ignoredHighlights.ts';

const EMPTY = { never: [], neverIds: {} };

test('V118-30 ignoring by id survives a rename, by name works without an id', () => {
  const h = withIgnored(EMPTY, { id: '7', login: 'Bob' }, 500)!;
  assert.deepEqual(h, { never: ['bob'], neverIds: { bob: '7' } });
  assert.ok(isIgnored(h, { id: '7', login: 'bob_new' }), 'renamed');
  assert.ok(isIgnored(h, { id: null, login: 'BOB' }), 'only the name known');
  assert.ok(!isIgnored(h, { id: '8', login: 'bob' }), 'someone else has the old name now');
  assert.deepEqual(withoutIgnored(h, { id: '7', login: 'bob_new' }), EMPTY);

  const old = { never: ['nightbot'], neverIds: {} };
  assert.ok(isIgnored(old, { id: '1', login: 'nightbot' }), 'a row from an older version or an import');
  assert.deepEqual(withoutIgnored(old, { id: '1', login: 'nightbot' }), EMPTY);
});

test('V118-30 nobody twice, and the list has an end', () => {
  const h = { never: ['bob'], neverIds: { bob: '7' } };
  assert.equal(withIgnored(h, { id: '7', login: 'bob_new' }, 500), null);
  assert.equal(withIgnored(h, { id: null, login: '@Bob ' }, 500), null);
  assert.equal(withIgnored(h, { id: '9', login: 'amy' }, 1), null);
  assert.deepEqual(withIgnored(h, { id: '8', login: 'bob' }, 500), { never: ['bob'], neverIds: { bob: '8' } });
});

test('V118-30 the name menu: under Hide, for anyone, and it says which way', () => {
  const rows = (ignored: boolean, who: 'viewer' | 'out' = 'viewer') =>
    resolveMenu(NAME_DEF, undefined, { ...nameSample(who), ignored }).flatMap((e) => (e === 'separator' ? [] : [e.label]));
  const off = rows(false);
  assert.equal(off[off.indexOf('Hide user for me') + 1], 'Ignore highlights');
  assert.ok(rows(true).includes('Allow highlights') && !rows(true).includes('Ignore highlights'));
  assert.ok(rows(false, 'out').includes('Ignore highlights'));
  assert.equal(NAME_DEF.items.find((i) => i.id === 'ignoreHighlights')?.renamable, false);
});

// The usercard's tick box: under the buttons, not on your own card, and with no open chat asked for.
test('V118-30 the usercard row', () => {
  const read = (f: string) => readFileSync(new URL(f, import.meta.url), 'utf8').replace(/\r\n/g, '\n');
  const card = read('../usercard/UsercardView.svelte');
  const at = (s: string) => card.indexOf(s);
  assert.match(card, /\{#if !isSelf\}\n\s*<IgnoreHighlights \{profile\} \/>/);
  assert.ok(at('<Actions ') < at('<IgnoreHighlights ') && at('<IgnoreHighlights ') < at('<ModBar'));
  const row = read('../usercard/IgnoreHighlights.svelte');
  assert.match(row, /<Checkbox\s/);
  assert.match(row, /label="Ignore highlights"/);
  assert.ok(!row.includes('usercardIpc'), 'only a setting: works without the chat open');
});
