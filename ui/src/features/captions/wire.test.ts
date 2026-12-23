import assert from 'node:assert/strict';
import { test } from 'node:test';

import { frame, HEADER } from './wire.ts';

test('the frame layout matches app/src/captions/frame.rs', () => {
  const b = frame({ session: 3, generation: 2, sequence: 9, start: 12.25 }, Int16Array.of(1, -2, 3));
  assert.equal(b.length, HEADER + 6);
  assert.deepEqual([...b.subarray(0, 4)], [...Buffer.from('CCA1')]);
  const d = new DataView(b.buffer);
  assert.equal(d.getUint32(4, true), 3);
  assert.equal(d.getUint32(8, true), 2);
  assert.equal(d.getUint32(12, true), 9);
  assert.equal(d.getFloat64(16, true), 12.25);
  assert.equal(d.getUint32(24, true), 3);
  assert.equal(d.getUint32(28, true), 0);
  assert.deepEqual([d.getInt16(32, true), d.getInt16(34, true), d.getInt16(36, true)], [1, -2, 3]);
});

test('a time Rust would refuse is sent as 0', () => {
  for (const start of [Number.NaN, -1, Number.POSITIVE_INFINITY]) {
    const d = new DataView(frame({ session: 1, generation: 1, sequence: 0, start }, new Int16Array(0)).buffer);
    assert.equal(d.getFloat64(16, true), 0);
  }
});
