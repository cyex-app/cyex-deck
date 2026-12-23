import { test } from 'node:test';
import assert from 'node:assert/strict';
import type { CaptionEvent, CaptionFeed } from './contract.ts';
import { session } from './captions.svelte.ts';
import { rolled, rows, steady } from './steady.ts';
import { wrap } from './wrap.ts';

test('V118-36 a half word waits for the rest of it', () => {
  const s = steady();
  assert.deepEqual(['why did cool ferre', 'why did cool ferret get ban', 'why did cool ferret get banned'].map((t) => s.next(t, false)),
    ['why did cool', 'why did cool ferret get', 'why did cool ferret get']);
  assert.equal(s.rest(), 'why did cool ferret get banned');
  assert.equal(s.next('why did cool ferret get banned that', false), 'why did cool ferret get banned', 'what showed stays');
});
test('V118-36 a translation shows what two revisions agree on', () => {
  const s = steady();
  assert.equal(s.next('I went to house', true), '');
  assert.equal(s.next('I went to the house', true), 'I went to');
  assert.equal(s.next('I was going to the house', true), 'I went to', 'one other opinion changes nothing');
  assert.equal(s.next('I was going to the house now', true), 'I was going to the house');
  assert.equal(s.next('', true), '');
});
test('V118-36 lines that moved up', () => {
  assert.equal(rolled(['a b', 'c'], ['a b', 'c d']), 0);
  assert.equal(rolled(['a b', 'c'], ['c d', 'e']), 1);
  assert.equal(rolled(['a b'], ['x']), 0);
  assert.equal(rolled([], ['x']), 0);
});

test('V118-36 only new words fade in, one after another', () => {
  const a = rows([], ['a b']), b = rows(a, ['a b', 'c d']), c = rows(b, ['c d e', 'f']);
  assert.deepEqual(a[0].words.map((w) => w.wait), [0, .09]);
  assert.equal(b[0].id, a[0].id); assert.equal(b[0].words[0], a[0].words[0]);
  assert.equal(c[0].id, b[1].id, 'a line that moved up is the same line'); assert.equal(c[0].words[0], b[1].words[0]);
  assert.deepEqual([c[0].words[2].wait, c[1].words[0].wait], [0, .09]);
  const many = rows([], [Array(21).fill('x').join(' ')])[0].words;
  assert.ok(Math.abs(many[20].wait - .4) < 1e-9, 'never far behind');
  assert.deepEqual(rows(c, []), []);
});
test('V118-36 while someone talks a line only grows or moves up by one', () => {
  // Words of 0.3 s with a half word at the end of every revision, short and long sentences.
  const said = ['to ask what am i allowed to ask why cool ferret got banned', 'a pro said am i allowed to ask why',
    'but they said', "we don't want to unban this guy in the middle of the stream today", 'so no'];
  for (const translated of [false, true]) {
    let sink!: Parameters<CaptionFeed['open']>[2], now = 0, lines: string[] = [];
    const feed: CaptionFeed = { open: (_t, _r, s) => { sink = s; return () => {}; },
      capabilities: () => ({ languages: ['en'], native: false, onDevice: true, translateToEnglish: true }) };
    const bad: string[] = [];
    const see = (text: string) => {
      const next = wrap(text, 34, 2, (s) => s.length);
      if (lines.length && next.join('\n') !== lines.join('\n')) {
        const up = rolled(lines, next), kept = lines.slice(up);
        if (up > 1 || !kept.every((l, i) => next[i]?.startsWith(l))) bad.push(`${lines.join(' / ')} → ${next.join(' / ')}`);
      }
      lines = next;
    };
    const s = session(feed, 'a', () => now, see, () => {});
    s.sync({ source: 'auto', spoken: 'en', show: 'original' });
    const wait = (t: number) => { for (const end = now + t; now < end; now += .25) s.tick(); };
    said.forEach((line, cue) => {
      const words = line.split(' '), start = now;
      let revision = 0;
      const send = (kind: CaptionEvent['kind'], text: string) => sink.event({ tile: 'a', generation: 1, cue, revision: ++revision, kind,
        start, end: now, text, source: 'onDevice', spoken: translated ? 'es' : 'en', shown: 'en' });
      for (let i = 2; i <= words.length; i += 2) {
        wait(.5);
        const half = words[i] ? ' ' + words[i].slice(0, 2) : '';
        send('partial', words.slice(0, i).join(' ') + half);
      }
      wait(.5); send('final', line); wait(.5);
    });
    assert.deepEqual(bad, [], translated ? 'translated' : 'original');
    wait(10);
    assert.deepEqual(lines, [], 'gone after a silence');
    sink.event({ tile: 'a', generation: 1, cue: 9, revision: 1, kind: 'final', start: now, end: now, text: 'Hello again', source: 'onDevice' });
    assert.deepEqual(lines, ['Hello again'], 'nothing from before the silence comes back');
  }
});
