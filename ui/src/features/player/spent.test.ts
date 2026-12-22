import assert from 'node:assert/strict';
import { test } from 'node:test';

import { free, freeAppended, freeParts, isMedia, readFreed, readPieces, SPENT_MIN } from './spent.ts';

const box = (type: string, size = SPENT_MIN * 2): Uint8Array => {
  const d = new Uint8Array(size);
  for (let i = 0; i < 4; i++) d[4 + i] = type.charCodeAt(i);
  return d;
};

class Bus {
  f = new Map<string, (e: string, d: never) => void>();
  on(e: string, f: (e: string, d: never) => void) {
    this.f.set(e, f);
  }
  fire(e: string, d: unknown) {
    this.f.get(e)!(e, d as never);
  }
}

test('V118-P2 free lets go of a whole buffer only', () => {
  const whole = box('moof');
  assert.equal(free(whole), true);
  assert.equal(whole.byteLength, 0);
  const big = box('moof', SPENT_MIN * 4);
  assert.equal(free(big.subarray(0, SPENT_MIN * 2)), false);
  assert.equal(free(big.subarray(8)), false);
  assert.equal(big.byteLength, SPENT_MIN * 4);
  assert.equal(free(new Uint8Array(16)), false);
  assert.equal(free(undefined), false);
});

test('V118-P2 an append frees its media after it is done, never an init segment', () => {
  const bus = new Bus();
  freeAppended(bus, { appending: 'a', appended: 'b' });
  const chunkMeta = {};
  const init = box('ftyp');
  const media = box('moof');
  const sound = box('moof');
  bus.fire('a', { type: 'video', data: init, chunkMeta });
  bus.fire('a', { type: 'video', data: media, chunkMeta });
  bus.fire('a', { type: 'audio', data: sound, chunkMeta });
  assert.ok(isMedia(media) && !isMedia(init));
  bus.fire('b', { type: 'video', chunkMeta });
  assert.ok(init.byteLength > 0 && media.byteLength > 0, 'the init was first');
  bus.fire('b', { type: 'video', chunkMeta });
  assert.equal(media.byteLength, 0);
  assert.ok(init.byteLength > 0);
  assert.ok(sound.byteLength > 0, 'the other track is still going in');
  bus.fire('b', { type: 'audio', chunkMeta });
  assert.equal(sound.byteLength, 0);
  // An append nobody announced (another chunk) changes nothing.
  bus.fire('b', { type: 'video', chunkMeta: {} });
});

test('V118-P2 a failed append is left alone and does not shift the next chunk', () => {
  const bus = new Bus();
  freeAppended(bus, { appending: 'a', appended: 'b' });
  const [one, two] = [{}, {}];
  const failed = box('moof');
  const next = box('moof');
  bus.fire('a', { type: 'video', data: failed, chunkMeta: one });
  bus.fire('a', { type: 'video', data: next, chunkMeta: two });
  bus.fire('b', { type: 'video', chunkMeta: two });
  assert.ok(failed.byteLength > 0);
  assert.equal(next.byteLength, 0);
});

test('V118-P2 joined parts go after hls.js took them, a single one stays', () => {
  const video = { data1: box('moof'), data2: box('mdat') };
  const audio = { data1: box('moof') };
  let seen = 0;
  const t = { onTransmuxComplete: () => void (seen = video.data1.byteLength + video.data2.byteLength) };
  freeParts(t);
  (t.onTransmuxComplete as (r: unknown) => void)({ remuxResult: { video, audio } });
  assert.equal(seen, SPENT_MIN * 4, 'whole while hls.js reads them');
  assert.equal(video.data1.byteLength + video.data2.byteLength, 0);
  assert.ok(audio.data1.byteLength > 0);
  (t.onTransmuxComplete as (r: unknown) => void)({});
});

const body = (chunks: Uint8Array[], fail = false): Response =>
  ({
    body: new ReadableStream({
      pull(c) {
        const next = chunks.shift();
        if (next) c.enqueue(next);
        else if (fail) c.error(new Error('gone'));
        else c.close();
      },
    }),
  }) as unknown as Response;
const chunk = (n: number, v: number) => new Uint8Array(n).fill(v);

test('V118-P2 pieces come joined, in order, and the small chunks go', async () => {
  const [a, b, c, d] = [chunk(3000, 1), chunk(3000, 2), chunk(9000, 3), chunk(2000, 4)];
  const got: number[][] = [];
  const stats = { loaded: 0 };
  const end = await readPieces(body([a, b, c, d]), stats, {}, 5000, (_s, _c, data) => {
    const u = new Uint8Array(data);
    got.push([u.length, u[0], u[u.length - 1]]);
  });
  assert.deepEqual(got, [
    [6000, 1, 2],
    [9000, 3, 3],
    [2000, 4, 4],
  ]);
  assert.equal(stats.loaded, 17000);
  assert.equal(end.byteLength, 0);
  assert.equal(a.byteLength + b.byteLength, 0, 'joined ones are let go');
  assert.equal(c.byteLength, 9000, 'a piece on its own is handed on as it is');
});

test('V118-P2 a broken load rejects without a reason, as in hls.js', async () => {
  let reason: unknown = 'none';
  await readPieces(body([chunk(100, 1)], true), { loaded: 0 }, {}, 5000, () => assert.fail('too small to pass on')).catch((e) => (reason = e));
  assert.equal(reason, undefined);
  assert.equal(readFreed({}), false);
  const l = { loadProgressively: () => 0 };
  assert.equal(readFreed(l), true);
  assert.equal(l.loadProgressively as unknown, readPieces);
});
