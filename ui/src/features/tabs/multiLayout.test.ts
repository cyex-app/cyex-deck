import assert from 'node:assert/strict';
import { test } from 'node:test';

import { currentLayout, defaultLayout, keptLayout, mainFirst, mainTile, type MultiLayout, newcomers, offered, plan, readingOrder } from './multiLayout.ts';

const ids = (n: number) => Array.from({ length: n }, (_, i) => `t${i + 1}`);
/** As the tab holds it. */
const columns = (l: MultiLayout, order: string[]) => plan(l, order).map((c) => ({ size: c.size, tiles: c.tiles.map((id) => ({ id })) }));
const shape = (l: MultiLayout, n: number) => plan(l, ids(n)).map((c) => c.tiles.length);

test('the layouts for 2 to 9 tiles', () => {
  assert.deepEqual([2, 3, 4, 5, 6, 7, 8, 9].map((n) => shape('grid', n)), [[1, 1], [2, 1], [2, 2], [2, 2, 1], [2, 2, 2], [3, 2, 2], [3, 3, 2], [3, 3, 3]]);
  assert.deepEqual([2, 3, 4, 5, 6, 7, 8, 9].map((n) => shape('main', n)), [[1, 1], [1, 2], [1, 3], [1, 4], [1, 3, 2], [1, 3, 3], [1, 4, 3], [1, 4, 4]]);
  for (let n = 2; n <= 9; n++) assert.deepEqual(shape('columns', n), Array(n).fill(1));
  for (let n = 2; n <= 9; n++) {
    const [large, ...small] = plan('main', ids(n));
    assert.deepEqual(large.tiles, ['t1']);
    assert.ok(small.every((c) => c.size * 3 === large.size));
  }
});

test('no tile is lost or doubled, more than nine too', () => {
  for (let n = 1; n <= 14; n++)
    for (const l of ['grid', 'main', 'columns'] as const) {
      assert.deepEqual(plan(l, ids(n)).flatMap((c) => c.tiles).sort(), ids(n).sort(), `${l} ${n}`);
      assert.ok(plan(l, ids(n)).every((c) => c.tiles.length > 0), `${l} ${n}: no empty column`);
    }
  assert.deepEqual(plan('grid', []), []);
});

test('picking again or going round leaves the tiles in order', () => {
  for (let n = 2; n <= 9; n++) {
    let now = columns('grid', ids(n));
    for (const l of ['grid', 'main', 'main', 'columns', 'grid', 'columns', 'main', 'grid'] as const) {
      now = columns(l, readingOrder(now));
      assert.deepEqual(readingOrder(now), ids(n), `${l} ${n}`);
    }
  }
});

test('the layout that is on is found, with dragged dividers too', () => {
  for (let n = 2; n <= 9; n++) for (const l of offered(n)) assert.equal(currentLayout(columns(l, ids(n))), l, `${l} ${n}`);
  const wider = columns('main', ids(4));
  wider[0].size = 5;
  assert.equal(currentLayout(wider), 'main');
  const even = columns('main', ids(4)).map((c) => ({ ...c, size: 1 }));
  assert.equal(currentLayout(even), null, 'nothing large');
  assert.equal(currentLayout([{ size: 1, tiles: [{ id: 'a' }, { id: 'b' }, { id: 'c' }] }]), null, 'one under the other');
  assert.equal(currentLayout([{ size: 1, tiles: [{ id: 'a' }] }]), null);
  assert.equal(currentLayout([]), null);
});

test('only layouts that differ are offered', () => {
  assert.deepEqual([0, 1, 2, 3, 9].map(offered), [[], [], ['main', 'columns'], ['grid', 'main', 'columns'], ['grid', 'main', 'columns']]);
  for (let n = 2; n <= 9; n++) assert.ok(offered(n).includes(defaultLayout(n)), `${n}`);
});

test('a picked layout stays when channels join, the starting one does not', () => {
  assert.equal(keptLayout(columns('columns', ids(3))), null, 'three side by side grow into a grid');
  assert.equal(keptLayout(columns('grid', ids(4))), null);
  assert.equal(keptLayout(columns('columns', ids(4))), 'columns');
  assert.equal(keptLayout(columns('main', ids(3))), 'main');
  assert.equal(keptLayout(columns('columns', ids(1))), null);
});

test('the large one has the sound, else the first unmuted stream, else the first', () => {
  const tile = (id: string, muted: boolean, player = true, feed: string | null = null) => ({ id, muted, feed, show: { player } });
  const all = [tile('chat', false, false), tile('a', true), tile('b', false)];
  assert.equal(mainTile('a', all), 'a');
  assert.equal(mainTile(null, all), 'b');
  assert.equal(mainTile(null, [tile('chat', false, false), tile('a', true)]), 'a');
  assert.equal(mainTile(null, [tile('chat', false, false)]), 'chat');
  assert.equal(mainTile(null, []), null);
  assert.deepEqual(mainFirst(ids(3), 't3'), ['t3', 't1', 't2']);
  assert.deepEqual(mainFirst(ids(3), 'gone'), ids(3));
  assert.deepEqual(mainFirst(ids(3), null), ids(3));
});

test('channels already in the tab are not added again', () => {
  const tiles = [{ feed: null, channel: { id: '1' } }, { feed: 'Mentions', channel: { id: '2' } }];
  assert.deepEqual(newcomers([{ id: '1' }, { id: '2' }, { id: '3' }, { id: '3' }], tiles), [{ id: '2' }, { id: '3' }]);
});
