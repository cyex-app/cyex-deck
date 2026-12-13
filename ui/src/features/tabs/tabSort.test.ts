import assert from 'node:assert/strict';
import { test } from 'node:test';
import { applyOrder, restoreOrder, type SortTab, sortedIds, snapshot } from './tabSort.ts';

const tab = (id: string, name: string, viewers: number | null = null, extra: Partial<SortTab> = {}): SortTab => ({
  id,
  name,
  group: null,
  pinned: false,
  viewers,
  ...extra,
});

test('V115-02 A-Z and Z-A ignore case and read numbers as numbers', () => {
  const list = [tab('1', 'bravo'), tab('2', 'Alpha'), tab('3', 'room10'), tab('4', 'room2'), tab('5', 'charlie')];
  assert.deepEqual(sortedIds(list, 'az'), ['2', '1', '5', '4', '3']);
  assert.deepEqual(sortedIds(list, 'za'), ['3', '4', '5', '1', '2']);
});

test('V115-02 same names keep their order, both ways', () => {
  const list = [tab('1', 'same'), tab('2', 'Same'), tab('3', 'a')];
  assert.deepEqual(sortedIds(list, 'az'), ['3', '1', '2']);
  assert.deepEqual(sortedIds(list, 'za'), ['1', '2', '3']);
});

test('V115-02 live first keeps the order inside each side', () => {
  const list = [tab('1', 'a'), tab('2', 'b', 5), tab('3', 'c'), tab('4', 'd', 900), tab('5', 'e', 0)];
  assert.deepEqual(sortedIds(list, 'live'), ['2', '4', '5', '1', '3']);
});

test('V115-02 most viewers first, offline behind in their order', () => {
  const list = [tab('1', 'a'), tab('2', 'b', 5), tab('3', 'c'), tab('4', 'd', 900), tab('5', 'e', 5)];
  assert.deepEqual(sortedIds(list, 'viewers'), ['4', '2', '5', '1', '3']);
});

test('V115-02 pinned tabs keep their place and are not sorted', () => {
  const list = [tab('p2', 'zed', null, { pinned: true }), tab('p1', 'abe', null, { pinned: true }), tab('c', 'c'), tab('b', 'b'), tab('a', 'a')];
  assert.deepEqual(sortedIds(list, 'az'), ['p2', 'p1', 'a', 'b', 'c']);
});

test('V115-02 a group stays where it is and sorts inside; loose tabs sort around it', () => {
  const g = { group: 'g' };
  const list = [tab('x', 'x'), tab('g2', 'g-b', null, g), tab('g1', 'g-a', null, g), tab('m', 'm'), tab('c', 'c')];
  assert.deepEqual(sortedIds(list, 'az'), ['c', 'g1', 'g2', 'm', 'x']);
  // A loose tab between two groups keeps standing between them.
  const two = [tab('a1', 'z', null, { group: 'a' }), tab('l', 'k'), tab('b1', 'y', null, { group: 'b' }), tab('l2', 'c')];
  assert.deepEqual(sortedIds(two, 'az'), ['a1', 'l2', 'b1', 'l']);
});

test('V115-02 a pinned tab in a group is left alone, the others sort', () => {
  const g = { group: 'g' };
  const list = [tab('p', 'z', null, { ...g, pinned: true }), tab('b', 'b', null, g), tab('a', 'a', null, g)];
  assert.deepEqual(sortedIds(list, 'az'), ['p', 'a', 'b']);
});

test('V115-02 an already sorted bar gives the same order (nothing to do)', () => {
  const list = [tab('1', 'a'), tab('2', 'b'), tab('3', 'c')];
  assert.deepEqual(sortedIds(list, 'az'), snapshot(list));
  assert.deepEqual(sortedIds([], 'az'), []);
});

test('V115-02 restoring: closed tabs stay closed, new ones go behind', () => {
  assert.deepEqual(restoreOrder(['a', 'b', 'c', 'd'], ['d', 'x', 'b', 'a', 'y']), ['a', 'b', 'd', 'x', 'y']);
  assert.deepEqual(restoreOrder(['a', 'b'], ['b', 'a']), ['a', 'b']);
});

/** A bar that does what Rust's `order` does (one move at a time; `refuse`d tabs stay put), and
 * counts the edits sent. */
function bar(start: string[], refuse: (tab: string) => boolean = () => false) {
  const state = { ids: [...start], edits: 0 };
  return {
    state,
    io: {
      ids: () => state.ids,
      order: async (want: string[]) => {
        state.edits++;
        for (let guard = want.length + 1; guard > 0; guard--) {
          const goal = restoreOrder(want, state.ids);
          const at = state.ids.findIndex((id, i) => id !== goal[i]);
          if (at < 0 || refuse(goal[at])) return;
          const rest = state.ids.filter((id) => id !== goal[at]);
          rest.splice(rest.indexOf(state.ids[at]), 0, goal[at]);
          state.ids = rest;
        }
      },
    },
  };
}

test('V115-P1 applyOrder sends one edit for a whole sort, none when nothing changes', async () => {
  const b = bar(['a', 'b', 'c', 'd', 'e']);
  assert.equal(await applyOrder(['e', 'd', 'c', 'b', 'a'], b.io), true);
  assert.deepEqual(b.state.ids, ['e', 'd', 'c', 'b', 'a']);
  assert.equal(b.state.edits, 1);
  const done = bar(['a', 'b']);
  assert.equal(await applyOrder(['a', 'b'], done.io), true);
  assert.equal(done.state.edits, 0);
});

test('V115-02 undo after tabs were opened and closed', async () => {
  const before = ['a', 'b', 'c', 'd'];
  // Sorted, then b closed and x opened (at the end): one edit, closed tabs stay closed, new ones go behind.
  const b = bar(['d', 'c', 'a', 'x']);
  assert.equal(await applyOrder(before, b.io), true);
  assert.deepEqual(b.state.ids, ['a', 'c', 'd', 'x']);
  assert.equal(b.state.edits, 1);
});

test('V115-02 applyOrder says so when Rust kept a tab in place', async () => {
  const b = bar(['a', 'b', 'c'], () => true);
  assert.equal(await applyOrder(['c', 'b', 'a'], b.io), false);
  assert.equal(b.state.edits, 1);
});

test('V115-02 two sorts, two undos: each goes back one step', async () => {
  const start = ['c', 'a', 'b'];
  const b = bar(start);
  const first = snapshot(b.state.ids.map((id) => ({ id })));
  await applyOrder(['a', 'b', 'c'], b.io);
  const second = [...b.state.ids];
  await applyOrder(['c', 'b', 'a'], b.io);
  await applyOrder(second, b.io);
  assert.deepEqual(b.state.ids, ['a', 'b', 'c']);
  await applyOrder(first, b.io);
  assert.deepEqual(b.state.ids, start);
  assert.equal(b.state.edits, 4);
});
