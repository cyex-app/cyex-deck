import assert from 'node:assert/strict';
import { test } from 'node:test';

import { clampSide, draggedWidth, keyedWidth, SIDE_MIN, sideMax, sideWidth } from './sideWidth.ts';

test('V116-15 the widest a side bar gets is 40 % of the window, never past the main area minimum', () => {
  assert.equal(sideMax(1600), 640);
  assert.equal(sideMax(1000), 400);
  assert.equal(sideMax(500), 180);
  assert.equal(sideMax(300), SIDE_MIN);
});

test('V116-15 a width is clamped between the minimum and the window cap', () => {
  assert.equal(clampSide(10, 1200), SIDE_MIN);
  assert.equal(clampSide(9999, 1000), 400);
  assert.equal(clampSide(200.4, 1200), 200);
  assert.equal(clampSide(Number.NaN, 1200), SIDE_MIN);
});

test('V116-15 nothing stored keeps the default; a stored width is clamped to this window', () => {
  assert.equal(sideWidth(0, 179, 1200), 179);
  assert.equal(sideWidth(0, undefined, 1200), undefined);
  assert.equal(sideWidth(300, 179, 1200), 300);
  assert.equal(sideWidth(600, 179, 800), 320);
});

test('V116-15 a left bar grows going right, a right bar going left', () => {
  assert.equal(draggedWidth('left', 180, 40, 1600), 220);
  assert.equal(draggedWidth('right', 180, 40, 1600), 140);
  assert.equal(draggedWidth('right', 180, -40, 1600), 220);
  assert.equal(draggedWidth('left', 180, -500, 1600), SIDE_MIN);
});

test('V116-15 arrows pointing away from the bar widen it, shift steps further', () => {
  assert.equal(keyedWidth('left', 'ArrowRight', 180, 1600, false), 188);
  assert.equal(keyedWidth('left', 'ArrowLeft', 180, 1600, true), 148);
  assert.equal(keyedWidth('right', 'ArrowLeft', 180, 1600, false), 188);
  assert.equal(keyedWidth('right', 'ArrowRight', 180, 1600, false), 172);
  assert.equal(keyedWidth('left', 'ArrowUp', 180, 1600, false), null);
});
