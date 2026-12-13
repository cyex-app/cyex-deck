import assert from 'node:assert/strict';
import { test } from 'node:test';
import { menuProblems, type MenuItem } from '../../components/menuItems.ts';
import { positionItems } from './barPosition.ts';

test('V115-03 the position rows follow the menu rules and carry no hint', () => {
  const list = positionItems('top', () => {});
  assert.deepEqual(menuProblems(list), []);
  const rows = list as MenuItem[];
  assert.deepEqual(rows.map((r) => r.label), ['Top', 'Above chat', 'Bottom', 'Left', 'Right']);
  assert.ok(rows.every((r) => r.hint === undefined), 'a hint squeezes the label');
  assert.equal(rows.filter((r) => r.info).length, 1);
  assert.equal(rows[1].info, 'Only when the chat is beside the stream.');
});

test('V115-03 exactly the current side is checked, and a pick hands its side over', () => {
  const got: string[] = [];
  const list = positionItems('aboveChat', (s) => got.push(s)) as MenuItem[];
  assert.deepEqual(list.map((r) => !!r.checked), [false, true, false, false, false]);
  list[3].run!();
  assert.deepEqual(got, ['left']);
});
