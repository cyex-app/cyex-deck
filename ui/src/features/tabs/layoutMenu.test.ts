import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

import type { MenuItem } from '../../components/menuItems.ts';
import { TAB_DEF, tabSample } from '../../components/menus/defs/tab.ts';
import { layoutMenu } from './layoutMenu.ts';
import { type MultiLayout, plan } from './multiLayout.ts';

const ids = (n: number) => Array.from({ length: n }, (_, i) => `t${i}`);
const tab = (l: MultiLayout, n: number, tree?: unknown) => ({
  columns: plan(l, ids(n)).map((c) => ({ size: c.size, tiles: c.tiles.map((id) => ({ id })) })),
  tree,
});
const rows = (m: MenuItem | null) => (m?.items ?? []) as MenuItem[];
const none = () => {};

test('V119-37 the Layout choices are there from two tiles on', () => {
  assert.equal(layoutMenu(tab('columns', 1), 1, none), null);
  assert.deepEqual(rows(layoutMenu(tab('columns', 2), 2, none)).map((r) => r.label), ['One large', 'One column each']);
  for (const n of [3, 4, 6, 9]) assert.deepEqual(rows(layoutMenu(tab('grid', n), n, none)).map((r) => r.label), ['Grid', 'One large', 'One column each']);
});

test('V119-37 the layout in use is the one marked; none for one made by hand', () => {
  const on = (m: MenuItem | null) => rows(m).filter((r) => r.checked).map((r) => r.label);
  assert.deepEqual(on(layoutMenu(tab('grid', 4), 4, none)), ['Grid']);
  assert.deepEqual(on(layoutMenu(tab('main', 4), 4, none)), ['One large']);
  assert.deepEqual(on(layoutMenu(tab('columns', 4), 4, none)), ['One column each']);
  assert.deepEqual(on(layoutMenu(tab('grid', 4, { split: 'row' }), 4, none)), []);
});

test('V119-37 each row has its drawing and picks its layout', () => {
  const got: MultiLayout[] = [];
  const list = rows(layoutMenu(tab('grid', 4), 4, (l) => got.push(l)));
  assert.deepEqual(list.map((r) => r.art?.map((c) => c.rows)), [[2, 2], [1, 3], [1, 1, 1, 1]]);
  for (const r of list) r.run?.();
  assert.deepEqual(got, ['grid', 'main', 'columns']);
});

test('V119-37 the button in the title bar opens the tab menu’s own submenu', () => {
  const entry = layoutMenu(tab('grid', 4), 4, none);
  const row = TAB_DEF.items.find((i) => i.id === 'arrange');
  assert.equal(row?.build({ ...tabSample('viewer'), arrange: entry }), entry);
  // Both take it from `layoutEntry`; the button keeps no rows of its own.
  const button = readFileSync('ui/src/features/tabs/LayoutButton.svelte', 'utf8');
  assert.match(button, /layoutEntry\(tab\)/);
  assert.match(readFileSync('ui/src/features/tabs/menus.ts', 'utf8'), /arrange: one \? layoutEntry\(tab\)/);
});
