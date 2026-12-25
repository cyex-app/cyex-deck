import assert from 'node:assert/strict';
import { test } from 'node:test';

import {
  fitModview,
  CHAT_UNDER,
  fitShared,
  fitTile,
  HYSTERESIS,
  MIN,
  type ModArea,
  MODVIEW,
  MODVIEW_SHARE,
  stackColumns,
  STREAM_HEAD,
  tileNeed,
} from './fit.ts';
import { dragSizes, leaf, snapShare, split, type Split } from './panels.ts';

test('a roomy tile keeps the user layout', () => {
  assert.deepEqual(fitTile({ w: 1600, h: 900 }, 'right', 0.28), { side: 'right', ratio: 0.28, moved: false });
  assert.deepEqual(fitTile({ w: 1600, h: 900 }, 'top', 0.3), { side: 'top', ratio: 0.3, moved: false });
});

test('V118-99 with others in the tab the chat goes under the stream where that shows more', () => {
  const on = (w: number, h: number, moved = false) => fitShared({ w, h }, 'right', 0.28, moved);
  // One column each, on a full screen: two, three and four of them.
  for (const w of [793, 528, 396]) {
    const f = on(w, 955);
    assert.equal(f.side, 'bottom', `${w}`);
    // The picture has the full width, the chat everything under it.
    assert.equal(Math.round(955 * (1 - f.ratio)), Math.round(37 + (w * 9) / 16));
  }
  // The large one of One large: bigger picture, and the chat keeps its lines.
  const large = on(1190, 955);
  assert.equal(large.side, 'bottom');
  assert.ok(large.ratio * 955 >= CHAT_UNDER - 0.01);
  // A grid of four is too low for that: beside, as before.
  assert.deepEqual(on(793, 477), fitTile({ w: 793, h: 477 }, 'right', 0.28));
  // Settings with the chat over or under the stream stay.
  assert.deepEqual(fitShared({ w: 396, h: 955 }, 'top', 0.4), fitTile({ w: 396, h: 955 }, 'top', 0.4));
});

test('V118-99 a resize at the edge does not flicker', () => {
  let turned = false, turns = 0;
  for (const h of [...Array.from({ length: 60 }, (_, i) => 500 + i * 5), ...Array.from({ length: 60 }, (_, i) => 795 - i * 5)]) {
    const next = fitShared({ w: 793, h }, 'right', 0.28, turned).moved;
    if (next !== turned) turns++;
    turned = next;
  }
  assert.equal(turns, 2, 'once down, once back');
});

test('a narrow chat is widened before anything moves', () => {
  // 0.28 of 700 is 196 px: the chat gets its 240, the stream keeps 460.
  const f = fitTile({ w: 700, h: 500 }, 'right', 0.28);
  assert.equal(f.side, 'right');
  assert.equal(f.ratio, MIN.chatW / 700);
});

test('too narrow for both side by side: chat goes below the stream', () => {
  const f = fitTile({ w: 420, h: 700 }, 'left', 0.28);
  assert.equal(f.side, 'bottom');
  assert.ok(f.moved);
  // The stream keeps its 16:9 height at full width, the chat gets the rest.
  assert.equal(Math.round(f.ratio * 700), 700 - Math.round((420 * 9) / 16));
});

test('a moved layout waits for some extra room before it goes back', () => {
  const edge = MIN.chatW + MIN.streamW;
  const moved = fitTile({ w: edge - 1, h: 700 }, 'right', 0.28);
  assert.ok(moved.moved);
  assert.ok(fitTile({ w: edge + 10, h: 700 }, 'right', 0.28, true).moved, 'within the hysteresis it stays');
  assert.equal(fitTile({ w: edge + HYSTERESIS, h: 700 }, 'right', 0.28, true).moved, false);
  // Not moved yet: the same width keeps the user layout.
  assert.equal(fitTile({ w: edge + 10, h: 700 }, 'right', 0.28, false).moved, false);
});

test('a chat below a short stream goes beside it', () => {
  const f = fitTile({ w: 1200, h: 300 }, 'bottom', 0.28);
  assert.deepEqual([f.side, f.moved], ['right', true]);
});

test('F04 nothing fits: the chat keeps its minimum, the stream gets the rest', () => {
  // Beside leaves a 160 px wide stream (160x90 picture), under a 50 px tall one: beside.
  const f = fitTile({ w: 400, h: 250 }, 'right', 0.28);
  assert.deepEqual([f.side, f.moved], ['right', false]);
  assert.equal(Math.round(400 * f.ratio), MIN.chatW);
  // A tab pop-out at its smallest, under its 28 px bar.
  const pop = fitTile({ w: 320, h: 212 }, 'right', 0.28);
  assert.deepEqual([pop.side, Math.round(320 * pop.ratio)], ['right', MIN.chatW]);
  // One of three tiles in a 720x420 window: 240 wide, so the chat goes under a 130 px stream.
  const third = fitTile({ w: 240, h: 330 }, 'right', 0.28);
  assert.deepEqual([third.side, third.moved, Math.round(330 * third.ratio)], ['bottom', true, MIN.chatH]);
  // A chat on top stays on top when under wins.
  assert.equal(fitTile({ w: 240, h: 330 }, 'top', 0.28).side, 'top');
});

test('F04 smaller than the chat both ways: the chat takes the tile, the user side stays', () => {
  const f = fitTile({ w: 200, h: 150 }, 'left', 0.28);
  assert.deepEqual(f, { side: 'left', ratio: 1, moved: false });
});

test('a hidden tile (no size) keeps what it had', () => {
  assert.deepEqual(fitTile({ w: 0, h: 0 }, 'left', 0.4), { side: 'left', ratio: 0.4, moved: false });
});

test('narrow columns of chats stack, and come back with room to spare', () => {
  const chat = tileNeed(false, true);
  const cols = (n: number) => Array.from({ length: n }, () => ({ size: 1, tiles: [chat] }));
  assert.equal(stackColumns({ w: 1200, h: 800 }, cols(3)), false);
  assert.equal(stackColumns({ w: 600, h: 800 }, cols(3)), true, '200 px chats stack');
  assert.equal(stackColumns({ w: 3 * MIN.chatW + 10, h: 800 }, cols(3), true), true, 'within the hysteresis');
  assert.equal(stackColumns({ w: 3 * (MIN.chatW + HYSTERESIS), h: 800 }, cols(3), true), false);
  // Too short to stack them all: stays in columns.
  assert.equal(stackColumns({ w: 600, h: 500 }, cols(3)), false);
  assert.equal(stackColumns({ w: 600, h: 800 }, cols(1)), false, 'one column has nothing to stack');
});

// V102-26 The mod view inside a tab.
const area = (w: number, h: number, chat: ModArea['chat'] = null, partner: ModArea['partner'] = 'stream', share = MODVIEW_SHARE) => ({
  tile: { w, h },
  chat,
  partner,
  share,
});

test('chat under a wide stream: the mod view on the left half of the stream area', () => {
  const f = fitModview(area(2000, 1050, { side: 'bottom', ratio: 0.4 }));
  assert.deepEqual(f, { row: true, share: 0.5, hideChat: false, out: false });
});

test('chat beside a taller stream area: stream on top, the mod view below', () => {
  const f = fitModview(area(2000, 1050, { side: 'right', ratio: 0.28 }));
  assert.deepEqual(f, { row: false, share: 0.5, hideChat: false, out: false });
});

test('a stream-only tile splits by its shape, turning only past the hysteresis', () => {
  assert.equal(fitModview(area(1200, 700)).row, true);
  // About 20 px narrower than 16:9 under the header.
  const h = Math.round(((1000 + 20) * 9) / 16) + STREAM_HEAD;
  assert.equal(fitModview(area(1000, h)).row, false, 'taller than 16:9: top and bottom');
  const side = { row: true, share: 0.5, hideChat: false, out: false };
  assert.equal(fitModview(area(1000, h), side).row, true, 'within the hysteresis it stays side by side');
  const far = Math.round(((1000 + HYSTERESIS + 10) * 9) / 16) + STREAM_HEAD;
  assert.equal(fitModview(area(1000, far), side).row, false);
});

test('a dragged share keeps both panels at their minimum', () => {
  const f = fitModview(area(1000, 400, null, 'stream', 0.9));
  assert.equal(f.row, true);
  assert.equal(f.share, 1 - MIN.streamW / 1000);
  assert.equal(fitModview(area(1000, 400, null, 'stream', 0.1)).share, MIN.modviewW / 1000);
});

test('no room beside the chat: the chat steps aside, and needs extra room to come back', () => {
  const chat = { side: 'right' as const, ratio: MIN.chatW / 600 };
  const f = fitModview(area(600, 420, chat));
  assert.deepEqual([f.row, f.hideChat, f.out], [true, true, false]);
  // Just enough for the mod view next to the chat again: only once the chat wasn't hidden.
  const h = MIN.modviewH + MIN.streamH + STREAM_HEAD;
  const wide = { side: 'right' as const, ratio: MIN.chatW / (MIN.chatW + 400) };
  assert.equal(fitModview(area(MIN.chatW + 400, h + 10, wide)).hideChat, false);
  assert.equal(fitModview(area(MIN.chatW + 400, h + 10, wide), { ...f, row: false }).hideChat, true, 'within the hysteresis');
  assert.equal(fitModview(area(MIN.chatW + 400, h + HYSTERESIS, wide), { ...f, row: false }).hideChat, false);
});

test('no room even without the chat: it pops out', () => {
  const f = fitModview(area(400, 300, { side: 'bottom', ratio: 0.4 }));
  assert.deepEqual([f.out, f.hideChat], [true, false]);
  assert.equal(fitModview(area(MIN.modviewW + MIN.streamW - 1, MIN.modviewH + MIN.streamH + STREAM_HEAD - 1)).out, true);
  assert.equal(fitModview(area(MIN.modviewW + MIN.streamW, MIN.modviewH + STREAM_HEAD)).out, false, 'side by side just fits');
});

test('beside a chat with no stream it takes the whole rest', () => {
  assert.deepEqual(fitModview(area(900, 600, { side: 'right', ratio: 0.3 }, null)), { row: true, share: 1, hideChat: false, out: false });
  assert.equal(fitModview(area(500, 600, { side: 'right', ratio: 0.5 }, null)).hideChat, true);
  // The chat goes under the mod view before that (V102-24 with the mod view's size).
  assert.equal(fitTile({ w: 500, h: 700 }, 'right', 0.3, false, MODVIEW).side, 'bottom');
});

// V110-F07 What Rust's f32 share comes back as: the shortest decimal that reads back as the
// same f32 (serde_json via ryu), parsed by JS.
const echo = (x: number) => {
  for (let p = 1; p <= 9; p++) {
    const s = Number(x.toPrecision(p));
    if (Math.fround(s) === Math.fround(x)) return s;
  }
  return Math.fround(x);
};

test('F07 a divider let go at the stream least size keeps the layout, before and after the save', () => {
  const len = 1373;
  const box = { w: len, h: 700 };
  const mins = [MIN.streamW, MIN.chatW];
  const s = split('row', [leaf('stream'), leaf('chat')], [0.72, 0.28]) as Split;
  // Dragged all the way left: the stream at its 240 px, the chat has the rest.
  const sizes = dragSizes(s, { x: 0, y: 0, w: len, h: 700 }, 1, 0, mins);
  const drag = sizes[1];
  const during = fitTile(box, 'right', drag);
  const saved = fitTile(box, 'right', echo(drag));
  assert.equal(during.moved, false);
  assert.equal(saved.moved, false);
  assert.equal(saved.side, during.side);
  assert.ok(Math.abs(saved.ratio - during.ratio) * len < 0.01);
});

test('F07 every dragged share fits the same way once saved', () => {
  for (const len of [481, 700, 1000, 1373, 1920, 2560, 3840]) {
    const s = split('row', [leaf('stream'), leaf('chat')], [0.72, 0.28]) as Split;
    for (let at = 0; at <= len; at += 7) {
      const sizes = dragSizes(s, { x: 0, y: 0, w: len, h: 600 }, 1, at, [MIN.streamW, MIN.chatW]);
      const a = fitTile({ w: len, h: 600 }, 'right', sizes[1]);
      const b = fitTile({ w: len, h: 600 }, 'right', echo(sizes[1]));
      assert.equal(b.moved, a.moved, `${len} ${at}`);
      assert.equal(a.moved, false, `${len} ${at}`);
      assert.ok(Math.abs(a.ratio - b.ratio) * len < 0.01, `${len} ${at}`);
    }
  }
});

test('F07 a snapped share comes back from f32 exactly as sent', () => {
  for (let i = 0; i <= 1000; i++) {
    const v = snapShare(i / 1000 + 0.000037);
    assert.equal(echo(v), v);
  }
  // Kept inside its bounds even when rounding would cross one.
  assert.equal(snapShare(0.17478, 0.174781, 0.9), 0.1748);
  assert.equal(snapShare(0.82526, 0.1, 0.825259), 0.8252);
});
