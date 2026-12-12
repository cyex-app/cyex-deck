import assert from 'node:assert/strict';
import { test } from 'node:test';

import { prepend } from './historyDrip.ts';
import { Batch, capLines } from './roomLines.ts';

type L = { id: string; ts: number; sender?: { id: string }; gone?: boolean };
const lines = (n: number, first = 0): L[] => Array.from({ length: n }, (_, i) => ({ id: `m${first + i}`, ts: (first + i) * 10, sender: { id: 'u' } }));
const idsOf = (l: readonly L[]) => new Set(l.map((m) => m.id));
const sorted = (s: Set<string>) => [...s].sort();

test('V114 a batch copies the list once and keeps the id set in step', () => {
  const list = lines(5);
  const ids = idsOf(list);
  const b = new Batch(list, ids);
  b.add(lines(1, 5)[0]);
  const copy = b.list;
  b.add(lines(1, 6)[0]);
  b.add(lines(1, 6)[0]);
  assert.equal(b.list, copy, 'one copy for the whole batch');
  assert.notEqual(b.list, list, 'the list on screen is never changed');
  assert.equal(list.length, 5);
  assert.equal(b.list.length, 7, 'a repeated id is skipped');
  assert.deepEqual(sorted(ids), sorted(idsOf(b.list)));
});

test('V114 edit, remove, gap and wipe keep the ids in step', () => {
  const ids = idsOf(lines(6));
  const b = new Batch(lines(6), ids);
  b.edit((m) => ({ ...m, gone: true }), 'm2');
  assert.equal(b.list[2].gone, true);
  b.edit((m) => ({ ...m, gone: true }), 'nope');
  b.remove('m3');
  b.remove('nope');
  assert.ok(!ids.has('m3'));
  b.merge([{ id: 'g1', ts: 15, sender: { id: 'u' } }, { id: 'm1', ts: 10 }]);
  assert.deepEqual(
    b.list.map((m) => m.id),
    ['m0', 'm1', 'g1', 'm2', 'm4', 'm5'],
    'missed lines go in by time, known ones are skipped',
  );
  assert.deepEqual(sorted(ids), sorted(idsOf(b.list)));
  b.edit((m) => (m.id === 'm0' ? { ...m, gone: true } : null));
  assert.equal(b.list[0].gone, true);
  b.wipe();
  assert.equal(b.list.length, 0);
  assert.equal(ids.size, 0);
  b.add(lines(1, 9)[0]);
  assert.deepEqual(sorted(ids), ['m9']);
});

test('V114 an edit of a line that is not here changes nothing', () => {
  const list = lines(3);
  const b = new Batch(list, idsOf(list));
  b.edit(() => ({ id: 'x', ts: 0 }), 'gone');
  b.remove('gone');
  assert.equal(b.changed, false);
  assert.equal(b.list, list);
});

test('V114 the scrollback cut takes the cut ids out, in place only on a copy', () => {
  const list = lines(10);
  const ids = idsOf(list);
  const shared = capLines(list, ids, 6, false);
  assert.equal(shared.cut, 4);
  assert.notEqual(shared.list, list, 'a list someone else holds is copied');
  assert.equal(list.length, 10);
  assert.deepEqual(sorted(ids), sorted(idsOf(shared.list)));
  const own = lines(10);
  const ownIds = idsOf(own);
  const r = capLines(own, ownIds, 6, true);
  assert.equal(r.list, own, 'a batch copy is cut in place');
  assert.equal(own[0].id, 'm4');
  assert.equal(ownIds.size, 6);
  assert.deepEqual(capLines(own, ownIds, 6, true), { list: own, cut: 0 });
});

test('V114 history put above uses and fills the kept id set', () => {
  const list = lines(3, 10);
  const ids = idsOf(list);
  const out = prepend(list, [...lines(2, 8), lines(1, 10)[0]], ids);
  assert.deepEqual(
    out.map((m) => m.id),
    ['m8', 'm9', 'm10', 'm11', 'm12'],
  );
  assert.deepEqual(sorted(ids), sorted(idsOf(out)));
});

test('V114-M44 history that doesn\u2019t fit above the lines isn\u2019t counted as lines that left', async () => {
  const { aboveCut } = await import('./roomLines.ts');
  assert.deepEqual(aboveCut(50, 0), { dropped: 0, above: 50 }, 'all of it fit');
  assert.deepEqual(aboveCut(50, 20), { dropped: 0, above: 30 }, 'the cut took only history');
  assert.deepEqual(aboveCut(50, 70), { dropped: 20, above: 0 }, 'past the history: 20 lines on screen left');
  assert.deepEqual(aboveCut(0, 5), { dropped: 5, above: 0 });
});
