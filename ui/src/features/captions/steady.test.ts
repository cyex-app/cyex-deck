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

/** What the page draws of rows. */
const drawn = (r: ReturnType<typeof rows>) => r.map((l) => l.words.map((w) => w.text).join(' '));

test('V118-44 a word that grows is drawn as it is now', () => {
  const after = (...texts: string[]) => drawn(texts.reduce((r, t) => rows(r, t.split('\n')), [] as ReturnType<typeof rows>)).join('\n');
  assert.equal(after('i got ban', 'i got banned.'), 'i got banned.');
  assert.equal(after('why did cool ferre', 'why did cool ferret get'), 'why did cool ferret get');
  assert.equal(after('こん', 'こんにちは'), 'こんにちは');
  assert.equal(after('a b\nc d', 'c deep e'), 'c deep e', 'also in a line that moved up');
  const a = rows([], ['i got ban']), b = rows(a, ['i got banned then']);
  assert.equal(b[0].id, a[0].id, 'the same line');
  assert.deepEqual(b[0].words.map((w) => w.wait), [0, .09, .18, 0], 'a grown word does not wait again');
});
test('V118-44 what is drawn is what the session wants, for any revisions', () => {
  let seed = 7;
  const r = () => (seed = (seed * 48271) % 2147483647) / 2147483647;
  const pick = (n: number) => Math.floor(r() * n);
  const some = () => ['i', 'ban', 'ferret', 'to', 'stream', 'año', 'こん', 'שלום', 'antidisestablishmentarianism'][pick(9)];
  for (let i = 0; i < 4000; i++) {
    let sink!: Parameters<CaptionFeed['open']>[2], now = 1, want: string[] = [], row: ReturnType<typeof rows> = [];
    const feed: CaptionFeed = { open: (_t, _r, s) => { sink = s; return () => {}; },
      capabilities: () => ({ languages: [], native: true, onDevice: true, translateToEnglish: true }) };
    const width = 8 + pick(40), limit = 1 + pick(3), source = pick(8) ? 'onDevice' : 'native', translated = !!pick(2);
    const s = session(feed, 'a', () => now, (text) => { want = wrap(text, width, limit, (x) => x.length); row = rows(row, want); }, () => {});
    s.sync({ source: 'auto', spoken: 'auto', show: 'original' });
    let words: string[] = [], cue = 0, revision = 0, start = now;
    for (let k = 0; k < 14; k++) {
      const how = pick(6);
      if (how < 2 || !words.length) words.push(...Array.from({ length: 1 + pick(4) }, some));
      else if (how === 2) words[words.length - 1] += ['s', '.', 'ning'][pick(3)];
      else if (how === 3) words[pick(words.length)] = some();
      else if (how === 4) words = words.slice(0, pick(words.length + 1));
      const final = !pick(4);
      sink.event({ tile: 'a', generation: 1, cue, revision: ++revision, kind: final ? 'final' : 'partial', start, end: now + (source === 'native' ? 3 : 0),
        text: words.join(' '), source, spoken: 'es', shown: translated ? 'en' : 'es' });
      assert.deepEqual(drawn(row), want, `case ${i}, step ${k}`);
      for (let t = pick(6); t > 0; t--) { now += .25; s.tick(); assert.deepEqual(drawn(row), want, `case ${i}, step ${k}, later`); }
      assert.equal(new Set(row.map((l) => l.id)).size, row.length);
      if (final) { cue++; revision = 0; words = []; start = now; }
    }
  }
});

/** One line through a session, a tick every quarter second. `news`: [second, text]. What is on screen at each change. */
function played(news: [number, string][], langs: { spoken?: string; shown?: string }, seconds: number) {
  let sink!: Parameters<CaptionFeed['open']>[2], now = 0, last = '', i = 0;
  const seen: [number, string][] = [];
  const feed: CaptionFeed = { open: (_t, _r, s) => { sink = s; return () => {}; },
    capabilities: () => ({ languages: ['es'], native: false, onDevice: true, translateToEnglish: true }) };
  const s = session(feed, 'a', () => now, (text) => { if (text !== last) seen.push([now, last = text]); }, () => {});
  s.sync({ source: 'auto', spoken: 'es', show: 'en' });
  for (; now <= seconds; now += .25) {
    for (; i < news.length && news[i][0] <= now; i++) sink.event({ tile: 'a', generation: 1, cue: 1, revision: i + 1, kind: 'partial', start: 0, end: now, text: news[i][1], source: 'onDevice', ...langs });
    s.tick();
  }
  return seen;
}
/** As a translation does it: the whole line anew, its beginning too. */
const swinging: [number, string][] = ['he said the dog is', 'she said that the dog is here', 'he says the dog was here today', 'she said the dogs were here today with us',
  'he says the dog is here today with us and', 'she told the dog to come here today with us and them'].map((t, i) => [i * 2.25, t]);
const ES_EN = { spoken: 'es', shown: 'en' }, ES = { spoken: 'es', shown: 'es' }, FR = { spoken: 'fr', shown: 'fr' };

test('V118-50 a line that is rewritten rests 2,5 s before all of it shows', () => {
  assert.deepEqual(played([[0, 'i went to house']], ES_EN, 3), [[2.5, 'i went to house']]);
  // Between two revisions, 2,25 s apart, nothing unsure comes up.
  assert.deepEqual(played([[0, 'i went to house'], [2.25, 'i went to the house']], ES_EN, 3), [[2.25, 'i went to']]);
  assert.deepEqual(played([[0, 'fui a casa']], ES, 1), [[0, 'fui a'], [.75, 'fui a casa']], 'V119-23 Spanish like the others');
  assert.deepEqual(played([[0, 'je suis alle']], FR, 1), [[0, 'je suis'], [.75, 'je suis alle']], 'French and English as before');
  assert.deepEqual(played([[0, 'i went to']], { spoken: 'en', shown: 'en' }, 1), [[0, 'i went'], [.75, 'i went to']]);
});
test('V118-50 it never stands still for more than 4 s while news comes', () => {
  const seen = played(swinging, ES_EN, 13);
  assert.ok(seen.length >= 3 && seen[0][0] <= 4, JSON.stringify(seen));
  for (let i = 1; i < seen.length; i++) assert.ok(seen[i][0] - seen[i - 1][0] <= 4.25, JSON.stringify(seen));
  // Calmer than showing every revision.
  assert.ok(seen.length < swinging.length, JSON.stringify(seen));
});

test('V119-34 words that were on screen never fade in again', () => {
  const ids = (r: ReturnType<typeof rows>) => r.map((l) => l.id), waits = (r: ReturnType<typeof rows>) => r.map((l) => l.words.map((w) => w.wait));
  // As the tester saw it: the comma went, and the whole line came in anew.
  const a = rows([], ['I remember when I was in high school, I']), b = rows(a, ["I remember when I was in high school I wasn't"]);
  assert.deepEqual(ids(b), ids(a));
  assert.deepEqual(b[0].words.slice(0, 9).map((w) => w.wait), a[0].words.map((w) => w.wait), 'their elements stay as they are');
  assert.equal(b[0].words[9].wait, 0, 'only the new word fades in');
  // One line becomes two.
  const c = rows([], ["Two computer related classes. I don't know"]), d = rows(c, ['Two computer related classes.', "I don't know how"]);
  assert.equal(d[0].id, c[0].id);
  assert.deepEqual(waits(d)[1], [-1, -1, -1, 0]);
  // Another sentence is new.
  const e = rows(c, ['There is computing']);
  assert.ok(e[0].id !== c[0].id && e[0].words.every((w) => w.wait >= 0));
});
