import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

import type { OfflineScreen } from '../../ipc/bindings/OfflineScreen.ts';
import { PLAYERS } from '../tabs/hold.ts';
import { fileSize, pickFile, playsSmoothly, showing } from './offlineScreen.ts';

const H = 'https://media.cyex.tv/offline-screens/ab';
const screen = (x: Partial<OfflineScreen> = {}): OfflineScreen => ({
  id: 's',
  width: 3840,
  height: 2160,
  flashing: false,
  poster: `${H}/poster.webp`,
  files: [720, 1080, 2160].map((height) => ({ height, url: `${H}/${height}.mp4` })),
  ...x,
});

test('V118-34 what shows', () => {
  const s = screen();
  assert.equal(showing(null, 'animated', false, false), 'none');
  assert.equal(showing(s, 'off', false, false), 'none');
  assert.equal(showing(s, 'animated', false, false), 'clip');
  assert.equal(showing(s, 'still', false, false), 'still');
  assert.equal(showing(screen({ files: [] }), 'animated', false, false), 'still');
  assert.equal(showing(s, 'animated', true, false), 'ask', 'reduced motion');
  assert.equal(showing(screen({ flashing: true }), 'animated', false, false), 'ask');
  assert.equal(showing(s, 'animated', false, true), 'still', 'the clip failed');
  assert.equal(showing(screen({ poster: null }), 'animated', false, true), 'none');
  assert.equal(showing(screen({ poster: null, flashing: true }), 'animated', false, false), 'none', 'never plays unasked');
});

test('V118-34 the smallest file that covers the real pixels', async () => {
  const pick = async (width: number, height: number, smooth = true, s = screen()) => (await pickFile(s, { width, height }, async () => smooth))?.height ?? null;
  assert.equal(await pick(640, 360), 720);
  assert.equal(await pick(1280, 720), 720);
  assert.equal(await pick(1600, 900), 1080);
  assert.equal(await pick(2200, 1238), 1080, 'not wide enough for 4K');
  assert.equal(await pick(2560, 1440), 2160);
  assert.equal(await pick(2560, 1440, false), 1080, 'not smooth');
  assert.equal(await pick(3000, 600), 720, 'only the drawn part counts');
  assert.equal(await pick(900, 3000, true, screen({ width: 2160, height: 3840 })), 1080, 'upright: the largest usual one');
  assert.equal(await pick(2560, 1440, false, screen({ files: [{ height: 2160, url: 'x' }] })), null);
  assert.deepEqual(fileSize(screen({ width: 1280, height: 720 }), 1080), { width: 1280, height: 720 }, 'never enlarged');
});

test('V118-34 no answer about 4K means no', async () => {
  const s = screen();
  const says = (o: object) => ({ decodingInfo: async () => o }) as unknown as MediaCapabilities;
  assert.equal(await playsSmoothly(s, s.files[2], says({ supported: true, smooth: true })), true);
  assert.equal(await playsSmoothly(s, s.files[2], says({ supported: true, smooth: false })), false);
  const breaks = { decodingInfo: () => Promise.reject(new Error('x')) } as unknown as MediaCapabilities;
  assert.equal(await playsSmoothly(s, s.files[2], breaks), false);
});

test('V118-34 the clip is no player: marked, silent and left out of what plays', () => {
  const src = readFileSync(new URL('./OfflineScreen.svelte', import.meta.url), 'utf8');
  assert.match(src, /<video data-offline-screen/);
  assert.match(src, /v\.muted = /);
  assert.doesNotMatch(src, /hls|AudioContext|trackPlayer|useSound|mediaSession/i);
  assert.equal(PLAYERS, 'video:not([data-offline-screen])');
});

test('V118-87 a clip whose frame callback never comes (WebKitGTK, unseen video) shows once it moves', () => {
  const src = readFileSync(new URL('./OfflineScreen.svelte', import.meta.url), 'utf8');
  assert.match(src, /requestVideoFrameCallback\?\.\(first\);/);
  assert.match(src, /addEventListener\('timeupdate', \(\) => v\.currentTime > 0 && v\.readyState >= 2 && first\(\)\)/);
});

test('V118-88 on Linux the clip starts over at its end by hand, not by the loop attribute', () => {
  const src = readFileSync(new URL('./OfflineScreen.svelte', import.meta.url), 'utf8');
  assert.match(src, /if \(platform\.os !== 'linux'\) v\.loop = true;/);
  assert.match(src, /addEventListener\('ended', \(\) => \{\s+if \(!alive\) return;\s+v\.currentTime = 0;\s+void v\.play\(\)/);
});
