import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { OnAir } from '../../ipc/bindings/OnAir';
import { RECHECK_MS, startRecheck } from './recheck.ts';

const air = (id: string): OnAir => ({ kind: 'live', channel: { id, login: id, name: id, picture: null } });

test('the recheck runs once a minute and reports the current state each time', () => {
  let tick: (() => void) | null = null;
  let every = 0;
  let stopped = false;
  let now: OnAir | null = air('a');
  const sent: (OnAir | null)[] = [];
  const stop = startRecheck(
    () => now,
    (o) => sent.push(o),
    RECHECK_MS,
    (f, ms) => {
      every = ms;
      tick = f;
      return () => {
        stopped = true;
      };
    },
  );
  assert.equal(every, 60_000);
  assert.deepEqual(sent, []);
  tick!();
  now = air('b');
  tick!();
  now = null;
  tick!();
  assert.deepEqual(sent, [air('a'), air('b'), null]);
  assert.equal(stopped, false);
  stop();
  assert.equal(stopped, true);
});
