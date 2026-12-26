import assert from 'node:assert/strict';
import { test } from 'node:test';

// A .svelte.ts module: outside the compiler, $state is the plain value.
const g = globalThis as unknown as { $state: { <T>(v?: T): T | undefined; raw: <T>(v: T) => T } };
g.$state = Object.assign(<T>(v?: T) => v, { raw: <T>(v: T) => v });
const mod = await import('./chatScroll.svelte.ts');
const { ChatScroll } = mod;
const { CAP, FIRST, NEWER_STEP, SHRINK_MS, STEP, WINDOW } = await import('./lineWindow.ts');

/** Timers that run only when told. */
class FakeClock {
  t = 0;
  private timers = new Map<number, { at: number; fn: () => void }>();
  private next = 1;
  now = () => this.t;
  setTimeout = (fn: () => void, ms: number) => {
    const id = this.next++;
    this.timers.set(id, { at: this.t + ms, fn });
    return id;
  };
  clearTimeout = (id: unknown) => void this.timers.delete(id as number);
  advance(ms: number) {
    const end = this.t + ms;
    for (;;) {
      const due = [...this.timers].filter(([, x]) => x.at <= end).sort((a, b) => a[1].at - b[1].at)[0];
      if (!due) break;
      this.timers.delete(due[0]);
      this.t = due[1].at;
      due[1].fn();
    }
    this.t = end;
  }
}

type Msg = { id: string; ts: number };
const make = (from: number, n: number): Msg[] => Array.from({ length: n }, (_, i) => ({ id: `m${from + i}`, ts: (from + i) * 10 }));

function setup(n = 400, opts = { pauseOnHover: true, pauseStillTenths: 0 }, wide = true) {
  const msgs = make(0, n);
  const clock = new FakeClock();
  let shrinks = 0;
  const s = new ChatScroll({ lines: () => msgs, messages: () => msgs, onshrink: () => shrinks++ }, opts, clock);
  // Most tests start after the first frame (V108-C01): the whole window is drawn.
  if (wide) s.widen();
  const add = (k: number) => msgs.push(...make(msgs.length, k));
  return { s, msgs, clock, add, shrinks: () => shrinks };
}

// List metrics: a 600 px list with 20 px lines.
const at = (top: number, height = 8000, client = 600) => ({ top, height, client });
const bottom = (height = 8000) => at(height - 600, height);

test('following at the bottom draws the newest WINDOW lines', () => {
  const { s, add } = setup();
  assert.equal(s.following, true);
  assert.equal(s.paused, false);
  assert.equal(s.drawn.length, WINDOW);
  add(500);
  assert.equal(s.drawn.at(-1)!.id, 'm899');
  assert.equal(s.drawn.length, WINDOW);
  assert.equal(s.fresh, 0);
  assert.equal(s.scrolled(bottom()), null);
  assert.equal(s.pill, false);
});

test('scrolling up while lines arrive holds the window and counts them', () => {
  const { s, add } = setup();
  s.scrolled(bottom());
  s.leave();
  assert.equal(s.following, false);
  const first = s.drawn[0].id;
  add(40);
  assert.equal(s.drawn[0].id, first);
  assert.equal(s.drawn.length, WINDOW + 40);
  assert.equal(s.fresh, 40);
  s.measured(at(3000));
  assert.equal(s.pill, true);
});

test('a scroll that moved itself while following snaps back down', () => {
  const { s } = setup();
  s.scrolled(bottom());
  assert.equal(s.scrolled(at(7000)), 'bottom');
  assert.equal(s.following, true);
});

test('back at the bottom, the window shrinks after SHRINK_MS', () => {
  const { s, clock, add, shrinks } = setup();
  s.scrolled(bottom());
  s.leave();
  add(40);
  assert.equal(s.drawn.length, WINDOW + 40);
  assert.equal(s.scrolled(bottom(8800)), null);
  assert.equal(s.following, true);
  assert.equal(s.fresh, 0);
  clock.advance(SHRINK_MS - 1);
  assert.equal(s.drawn.length, WINDOW + 40);
  assert.equal(shrinks(), 0);
  clock.advance(1);
  assert.equal(s.drawn.length, WINDOW);
  assert.equal(shrinks(), 1);
});

test('V110-U6 shown() shrinks a window that waits for its timer, at once', () => {
  const { s, add, shrinks } = setup();
  s.scrolled(bottom());
  s.leave();
  add(40);
  s.scrolled(bottom(8800));
  assert.equal(s.drawn.length, WINDOW + 40);
  s.shown();
  assert.equal(s.drawn.length, WINDOW);
  assert.equal(shrinks(), 1);
  s.shown();
  assert.equal(shrinks(), 1, 'nothing waiting: nothing to do');
});

test('V110-U6 shown() leaves a window that is still held (scrolled up)', () => {
  const { s, add, shrinks } = setup();
  s.leave();
  add(10);
  s.shown();
  assert.equal(s.drawn.length, WINDOW + 10);
  assert.equal(shrinks(), 0);
});

test('leaving the bottom again before SHRINK_MS keeps the window', () => {
  const { s, clock, add, shrinks } = setup();
  s.leave();
  add(10);
  s.scrolled(bottom());
  clock.advance(1000);
  s.leave();
  clock.advance(1000);
  assert.equal(s.drawn.length, WINDOW + 10);
  assert.equal(shrinks(), 0);
});

test('near the top draws older lines, STEP at a time, once per draw', () => {
  const { s } = setup(1000);
  s.scrolled(bottom());
  s.leave();
  assert.equal(s.scrolled(at(100)), 'older');
  assert.equal(s.drawn.length, WINDOW + STEP);
  // Still drawing: no second step.
  assert.equal(s.scrolled(at(90)), null);
  s.grew();
  assert.equal(s.scrolled(at(80)), 'older');
  assert.equal(s.drawn.length, WINDOW + 2 * STEP);
});

test('V115-S4 older lines start two list heights before the top', () => {
  const { s } = setup(1000);
  s.scrolled(bottom());
  s.leave();
  assert.equal(s.scrolled(at(1300)), null);
  assert.equal(s.scrolled(at(1150)), 'older');
  assert.equal(s.drawn.length, WINDOW + STEP);
  // Lines put in above moved the view down, still near the top: the next step on the next scroll.
  s.grew();
  assert.equal(s.scrolled(at(1150 + 50 * 20)), null, 'far enough now');
});

test('a jump to an undrawn line draws it, then stops following', () => {
  const { s } = setup(1000);
  assert.equal(s.drawAround('m900'), false);
  assert.equal(s.drawAround('m120'), true);
  assert.equal(s.drawn[0].id, 'm70');
  assert.equal(s.drawAround('m120'), false);
  assert.equal(s.drawAround('nope'), false);
  s.jumped();
  assert.equal(s.following, false);
  assert.equal(s.drawn[0].id, 'm70');
});

test('a jump while following, then back down, shrinks again', () => {
  const { s, clock } = setup(1000);
  s.drawAround('m120');
  s.jumped();
  // V114 The capped window draws newer lines at its bottom until it reaches the newest.
  for (let i = 0; i < 10 && !s.following; i++) {
    s.scrolled(bottom());
    s.grew();
  }
  assert.equal(s.following, true);
  clock.advance(SHRINK_MS);
  assert.equal(s.drawn.length, WINDOW);
});

test('paused while a menu from the list is open', () => {
  const { s, add } = setup();
  s.menu(true);
  assert.equal(s.paused, true);
  assert.equal(s.following, true);
  const first = s.drawn[0].id;
  add(5);
  assert.equal(s.drawn[0].id, first);
  assert.equal(s.fresh, 5);
  s.measured(at(3000));
  assert.equal(s.pill, true);
  // A scroll the list didn't ask for stays put while paused.
  assert.equal(s.scrolled(at(3000)), null);
  s.menu(false);
  assert.equal(s.paused, false);
  assert.equal(s.fresh, 0);
});

test('the scrollbar drag leaves the bottom; a snap does not', () => {
  const { s } = setup();
  s.scrolled(bottom());
  // A programmatic move up (lines above sized in) while following: snap back.
  assert.equal(s.scrolled(at(7000)), 'bottom');
  assert.equal(s.following, true);
  s.drag(true);
  assert.equal(s.scrolled(at(6900)), null);
  assert.equal(s.following, false);
  // Dragging back down to the bottom follows again.
  assert.equal(s.scrolled(bottom()), null);
  assert.equal(s.following, true);
  s.drag(false);
});

test('the first placement ignores the hover pause (v1.07 t1)', () => {
  const { s } = setup();
  // A tab opens under a resting mouse: paused from the start.
  s.enter();
  assert.equal(s.paused, true);
  assert.equal(s.sticks, true);
  s.measured(at(0));
  assert.equal(s.pill, false);
  s.landed();
  s.measured(bottom());
  assert.equal(s.sticks, false);
  assert.equal(s.pill, false);
});

test('pause on hover until the mouse rests, and the pill', () => {
  const { s, clock, add } = setup(400, { pauseOnHover: true, pauseStillTenths: 20 });
  s.landed();
  s.enter();
  assert.equal(s.paused, true);
  assert.equal(s.fresh, 0);
  s.measured(at(3000));
  assert.equal(s.pill, false);
  add(3);
  assert.equal(s.fresh, 3);
  assert.equal(s.pill, true);
  clock.advance(1999);
  s.move();
  clock.advance(1999);
  assert.equal(s.paused, true);
  clock.advance(1);
  assert.equal(s.paused, false);
  assert.equal(s.sticks, true);
  assert.equal(s.fresh, 0);
  s.exit();
  assert.equal(s.paused, false);
});

test('V118-109 a window hidden with the mouse over chat: no pause until the mouse moves again', () => {
  const { s, clock, add } = setup(400);
  s.landed();
  s.enter(640, 300);
  assert.equal(s.paused, true);
  s.hidden();
  assert.equal(s.paused, false);
  assert.equal(s.sticks, true);
  add(900);
  clock.advance(2000);
  assert.equal(s.drawn.length, WINDOW, 'only the window is drawn while hidden');
  // Shown: the browser repeats the move where the mouse was.
  s.move(640, 300);
  assert.equal(s.paused, false);
  s.move(641, 300);
  assert.equal(s.paused, true);
  s.exit();
  assert.equal(s.paused, false);
  // Never over it: a move elsewhere doesn't pause.
  s.hidden();
  s.move(5, 5);
  assert.equal(s.paused, false);
});

test('hover does not pause when the setting is off', () => {
  const { s } = setup(400, { pauseOnHover: false, pauseStillTenths: 0 });
  s.enter();
  assert.equal(s.paused, false);
  assert.equal(s.configure({ pauseOnHover: true, pauseStillTenths: 0 }), true);
  assert.equal(s.paused, true);
});

test('configure with the same settings writes nothing (an $effect reruns it, V107-LH)', () => {
  const { s } = setup(400, { pauseOnHover: true, pauseStillTenths: 5 });
  s.enter();
  assert.equal(s.configure({ pauseOnHover: true, pauseStillTenths: 5 }), false);
  assert.equal(s.configure({ pauseOnHover: true, pauseStillTenths: 6 }), true);
  assert.equal(s.configure({ pauseOnHover: true, pauseStillTenths: 6 }), false);
  assert.equal(s.paused, true);
});

test('the pause key, and the pill clears both pauses', () => {
  const { s, add } = setup();
  s.landed();
  s.key(true);
  assert.equal(s.paused, true);
  add(2);
  assert.equal(s.fresh, 2);
  s.key(false);
  assert.equal(s.paused, false);
  s.enter();
  s.key(true);
  s.toNewest();
  assert.equal(s.paused, false);
  assert.equal(s.following, true);
});

test('an empty chat that is left counts nothing', () => {
  const msgs: Msg[] = [];
  const s = new ChatScroll({ lines: () => msgs, messages: () => msgs, onshrink: () => {} }, { pauseOnHover: true, pauseStillTenths: 0 }, new FakeClock());
  s.leave();
  msgs.push(...make(0, 3));
  assert.equal(s.fresh, 0);
});

test('typing lets a hover pause go until the mouse really moves (V108-C04)', () => {
  const { s } = setup(400, { pauseOnHover: true, pauseStillTenths: 0 });
  s.landed();
  s.enter(100, 200);
  assert.equal(s.paused, true);
  s.typed();
  assert.equal(s.paused, false);
  // Lines moving under a resting mouse: the same point isn't a move.
  s.move(100, 200);
  assert.equal(s.paused, false);
  s.move(101, 200);
  assert.equal(s.paused, true);
  s.exit();
  s.typed();
  assert.equal(s.paused, false);
});

test('the list keeps its bottom when its height changes (V108-C05)', () => {
  const { s } = setup();
  // At the bottom: stays there as the box grows (600 -> 560) and shrinks back.
  s.measured(bottom());
  assert.equal(s.resized(at(7400, 8000, 560), 600), 7440);
  s.measured(at(7440, 8000, 560));
  assert.equal(s.resized(at(7400, 8000, 600), 560), 7400);
  // Paused at the bottom: still the bottom.
  s.landed();
  s.enter();
  assert.equal(s.paused, true);
  s.measured(bottom());
  assert.equal(s.resized(at(7400, 8000, 520), 600), 7480);
  s.exit();
  // Scrolled up: same distance from the bottom, so the lines over the box stay over it.
  s.leave();
  s.measured(at(3000));
  assert.equal(s.resized(at(3000, 8000, 520), 600), 3080);
  s.measured(at(3080, 8000, 520));
  assert.equal(s.resized(at(3080, 8000, 600), 520), 3000);
  // Near the top it can't go above 0.
  s.measured(at(20));
  assert.equal(s.resized(at(20, 8000, 680), 600), 0);
});

test('keepBottom uses the top from before the change', () => {
  const { keepBottom } = mod;
  // 30 px from the bottom, the list grows 50: the browser pulled top to 7350 already.
  assert.equal(keepBottom({ top: 7370, client: 600 }, at(7350, 8000, 650), false), 7320);
  assert.equal(keepBottom({ top: 7370, client: 600 }, at(7350, 8000, 650), true), 7350);
  assert.equal(keepBottom({ top: 0, client: 600 }, at(0, 300, 600), false), 0);
});

test('V108-C01 a chat that opens draws FIRST lines, then the whole window once widened', () => {
  const { s, add } = setup(400, undefined, false);
  assert.equal(s.narrow, true);
  assert.equal(s.drawn.length, FIRST);
  assert.equal(s.drawn.at(-1)!.id, 'm399');
  add(5);
  assert.equal(s.drawn.length, FIRST);
  assert.equal(s.drawn.at(-1)!.id, 'm404');
  assert.equal(s.widen(), true);
  assert.equal(s.narrow, false);
  assert.equal(s.drawn.length, WINDOW);
  assert.equal(s.drawn.at(-1)!.id, 'm404');
  assert.equal(s.widen(), false);
});

test('V108-C01 a short chat draws all of it either way', () => {
  const { s } = setup(60, undefined, false);
  assert.equal(s.drawn.length, 60);
  s.widen();
  assert.equal(s.drawn.length, 60);
});

test('V108-C01 scrolled up before the widen: the held window starts at the FIRST lines', () => {
  const { s } = setup(400, undefined, false);
  s.leave();
  assert.equal(s.drawn.length, FIRST);
  assert.equal(s.drawn[0].id, 'm300');
  // Widening keeps what's drawn: the window holds its first line.
  s.widen();
  assert.equal(s.drawn[0].id, 'm300');
});

test('arrived: counts a burst bigger than the scrollback (V110-F93)', () => {
  const ids = (a: number, b: number) => Array.from({ length: b - a }, (_, i) => ({ id: `m${a + i}` }));
  // Anchor m99 taken with 100 lines and nothing cut yet: k = 100.
  assert.equal(mod.arrived(ids(0, 150), 'm99', 100, 0), 50);
  // 1.200 more arrived into a 100 line buffer: the anchor is gone, 1.100 were cut.
  assert.equal(mod.arrived(ids(1200, 1300), 'm99', 100, 1200), 1200);
  // No cut-off count: the list length is the floor.
  assert.equal(mod.arrived(ids(1200, 1300), 'm99', 100, 0), 100);
});

test('V110-A-idea cutSince: lines cut off the top count only once the reader\u2019s place is gone', () => {
  const ids = (a: number, b: number) => Array.from({ length: b - a }, (_, i) => ({ id: `m${a + i}` }));
  assert.equal(mod.cutSince(ids(0, 100), 'm5', 0, 0), 0, 'place still there');
  assert.equal(mod.cutSince(ids(1100, 1200), 'm5', 0, 1100), 1100, 'place gone: what was cut since');
  assert.equal(mod.cutSince(ids(1100, 1200), 'm5', 1000, 1100), 100);
  assert.equal(mod.cutSince(ids(0, 10), '', 0, 50), 0, 'no anchor');
});

test('V110-A-idea cut: the pill knows the lines lost under a paused reader', () => {
  const msgs = make(0, 100);
  let dropped = 0;
  const s = new ChatScroll({ lines: () => msgs, messages: () => msgs, dropped: () => dropped, onshrink: () => {} }, { pauseOnHover: true, pauseStillTenths: 0 }, new FakeClock());
  s.widen();
  s.leave();
  assert.equal(s.cut, 0);
  msgs.splice(0, msgs.length, ...make(1000, 100));
  dropped = 1000;
  assert.equal(s.cut, 1000);
});

test('V113-02 starting a reply from a line jumped to goes back to live', () => {
  const { s } = setup();
  s.landed();
  s.jumped();
  assert.equal(s.following, false);
  s.toNewest();
  assert.equal(s.following, true);
  assert.equal(s.pill, false);
});

test('V114 a pause in a busy chat draws CAP lines at most', () => {
  const { s, add } = setup(1000, { pauseOnHover: true, pauseStillTenths: 0 });
  s.scrolled(bottom());
  s.landed();
  s.enter(5, 5);
  assert.equal(s.paused, true);
  const first = s.drawn[0].id;
  add(5000);
  assert.equal(s.drawn.length, CAP, 'capped, not every line that came');
  assert.equal(s.drawn[0].id, first, 'what is drawn stays put');
  assert.equal(s.fresh, 5000, 'the pill still counts all of them');
  s.measured(bottom());
  assert.equal(s.pill, true, 'at the bottom of a cut window the pill still shows');
});

test('V114 following again after a capped pause goes straight to the newest lines', () => {
  const { s, add, shrinks } = setup(1000, { pauseOnHover: true, pauseStillTenths: 0 });
  s.scrolled(bottom());
  s.landed();
  s.enter(5, 5);
  add(3000);
  s.exit();
  assert.equal(s.paused, false);
  assert.equal(s.drawn.length, WINDOW);
  assert.equal(s.drawn.at(-1)!.id, 'm3999');
  assert.equal(shrinks(), 1, 'the list goes back to the bottom');
});

test('V114 scrolled up, new lines past the cap wait below; the bottom draws NEWER_STEP newer ones', () => {
  const { s, add, msgs } = setup(1000);
  s.scrolled(bottom());
  s.leave();
  const first = s.drawn[0].id;
  add(2000);
  assert.equal(s.drawn.length, CAP);
  assert.equal(s.drawn[0].id, first);
  assert.equal(s.scrolled(bottom()), 'newer');
  assert.equal(s.following, false, 'the bottom of a cut window is not the newest line');
  assert.equal(s.drawn.length, CAP);
  assert.equal(s.drawn[0].id, msgs[750 + NEWER_STEP].id);
  assert.equal(s.scrolled(bottom()), null, 'one step at a time');
  s.grew();
  assert.equal(s.scrolled(bottom()), 'newer');
});

test('V114 toNewest from a capped window draws the newest lines', () => {
  const { s, add, shrinks } = setup(1000);
  s.scrolled(bottom());
  s.leave();
  add(2000);
  s.toNewest();
  assert.equal(s.drawn.at(-1)!.id, 'm2999');
  assert.equal(s.drawn.length, WINDOW);
  assert.equal(shrinks(), 1);
});

test('V114 a jump to a line below a capped window draws it', () => {
  const { s, add } = setup(1000);
  s.scrolled(bottom());
  s.leave();
  add(2000);
  assert.ok(!s.drawn.some((m) => m.id === 'm2500'));
  assert.equal(s.drawAround('m2500'), true);
  assert.ok(s.drawn.some((m) => m.id === 'm2500'));
  assert.ok(s.drawn.length <= CAP);
});

test('V114 a jump far up while following stays capped', () => {
  const { s } = setup(5000);
  assert.equal(s.drawAround('m100'), true);
  assert.equal(s.following, false);
  assert.equal(s.drawn.length, CAP);
  assert.equal(s.drawn[0].id, 'm50');
});

test('V114-M44 history put above while scrolled up doesn\u2019t count as new lines', () => {
  const msgs = make(0, 100);
  let dropped = 0;
  let above = 0;
  const s = new ChatScroll({ lines: () => msgs, messages: () => msgs, dropped: () => dropped, above: () => above, onshrink: () => {} }, { pauseOnHover: true, pauseStillTenths: 0 }, new FakeClock());
  s.widen();
  s.leave();
  // 30 older lines go in above (the room keeps 130, its cap here); 200 new ones then push the
  // anchor out of a 100 line buffer: 230 cut, 200 came in.
  above = 30;
  msgs.splice(0, msgs.length, ...make(1000, 100));
  dropped = 230;
  assert.equal(s.fresh, 200);
});

test('V118-24 Linux: the window follows the list’s height, scrolling up still draws older lines', () => {
  const msgs = make(0, 400);
  let lines = 78;
  const s = new ChatScroll({ lines: () => msgs, messages: () => msgs, onshrink: () => {}, window: () => lines }, { pauseOnHover: true, pauseStillTenths: 0 }, new FakeClock());
  assert.equal(s.drawn.length, FIRST, 'opens as everywhere');
  assert.equal(s.widen(), true);
  assert.equal(s.drawn.length, 78);
  assert.equal(s.widen(), false);
  // The window got taller.
  lines = 120;
  assert.equal(s.narrow, true);
  s.widen();
  assert.equal(s.drawn.length, 120);
  s.leave();
  assert.equal(s.scrolled(at(900, 2400)), 'older');
  assert.equal(s.drawn.length, 120 + STEP);
});

test('V118-24 Linux: a picked line or selected text draws as many lines as elsewhere', () => {
  const msgs = make(0, 400);
  const s = new ChatScroll({ lines: () => msgs, messages: () => msgs, onshrink: () => {}, window: () => 78 }, { pauseOnHover: true, pauseStillTenths: 0 }, new FakeClock());
  s.widen();
  s.select(true);
  assert.equal(s.drawn.length, WINDOW);
  assert.equal(s.narrow, false, 'stays until the selection goes');
  s.select(false);
  assert.equal(s.narrow, true);
  s.widen();
  assert.equal(s.drawn.length, 78);
  s.pick(true);
  assert.equal(s.drawn.length, WINDOW, 'the arrow keys reach as far up');
  s.pick(false);
  s.widen();
  // Everywhere else nothing changes.
  const w = setup(400).s;
  w.select(true);
  assert.equal(w.drawn.length, WINDOW);
  assert.equal(w.narrow, false);
});
