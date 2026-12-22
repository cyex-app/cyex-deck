import assert from 'node:assert/strict';
import { mock, test } from 'node:test';

(globalThis as unknown as { $state: <T>(v: T) => T }).$state = (v) => v;
mock.timers.enable({ apis: ['setTimeout', 'Date'] });
const { toast } = await import('./toast.svelte.ts');
const { applyBusy } = await import('./twitchBusy.ts');

test('V117-18 the busy note shows once and goes when the wait is over', () => {
  let id = applyBusy(true, undefined);
  assert.deepEqual(toast.items.map((t) => t.text), ['Twitch is busy, retrying']);
  // Told twice: still one note.
  id = applyBusy(true, id);
  assert.equal(toast.items.length, 1);
  assert.equal(toast.items[0].count, 1);
  id = applyBusy(false, id);
  assert.equal(id, undefined);
  assert.equal(toast.items.length, 0);
});
