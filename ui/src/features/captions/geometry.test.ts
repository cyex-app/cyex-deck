import { test } from 'node:test';
import assert from 'node:assert/strict';
import { containRect } from '../player/videoRect.ts';
import { layout, safeRect, pullsUp, resize, rest, lift, snap, vertical, reposition } from './geometry.ts';

const desired = {place:{x:.3,y:.4},width:.5,size:1,maxLines:2};
const safe = {left:20,top:18,width:800,height:400};
test('G1 G2 • full border box inside the contained picture', () => {
  let seed = 0xc07580f;
  const r = () => (seed=(Math.imul(seed,1664525)+1013904223)>>>0)/4294967296;
  for(let i=0;i<100000;i++){
    const w=240+3600*r(), h=135+2025*r();
    const aspect=[9/16,16/9,32/9,1,4/3][i%5];
    const p=containRect(w,h,aspect,1);
    const a=safeRect(p,64*r(),80*r());
    const b=layout(a,p.height,{width:r()*2,place:{x:3*r()-1,y:3*r()-1},size:.5+r()*2.5,maxLines:1+i%3});
    assert.ok(b.minWidth<=a.width);
    if(a.height>=22 && a.width>=44) assert.ok(b.visible);
    if(!b.visible) continue;
    for(const v of [p,a]){
      assert.ok(b.left>=v.left-1e-6 && b.top>=v.top-1e-6);
      assert.ok(b.left+b.width<=v.left+v.width+1e-6 && b.top+b.height<=v.top+v.height+1e-6);
    }
  }
});
test('G3 G5 G6 G7 • size before placement, no hidden writes',()=>{
  const b=layout(safe,720,{...desired,width:3,place:{x:2,y:4}});
  assert.equal(b.width,800); assert.equal(b.left,20); assert.equal(b.top+b.height,418);
  const state=structuredClone(desired);
  const before=layout(safe,720,state);
  layout({...safe,width:82},135,state);
  assert.equal(layout({...safe,width:0},0,state).visible,false);
  assert.deepEqual(layout(safe,720,state),before);
  assert.equal(vertical(state.place,1).x,.3);
  assert.equal(layout({...safe,height:8},135,state).visible,false);
  assert.deepEqual(reposition(safe,b,1e4,-1e4,state.place),{x:.3,y:0});
});
// Review: tiles below 240x135, zero size, portrait in ultrawide, fractional DPR sizes, the
// overlay's own control insets, and the box after drags and resizes, not only after layout.
test('G1b • adversarial tiles, insets and gestures stay inside the picture', () => {
  let seed = 0x5eed;
  const r = () => (seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0) / 4294967296;
  const inside = (b: { left: number; top: number; width: number; height: number }, v: typeof b) =>
    b.left >= v.left - 1e-6 && b.top >= v.top - 1e-6 &&
    b.left + b.width <= v.left + v.width + 1e-6 && b.top + b.height <= v.top + v.height + 1e-6;
  const sizes = [[0, 0], [1, 1], [44, 22], [60, 34], [120, 68], [239, 134], [3840, 400], [400, 3840], [5120, 1440]];
  for (let i = 0; i < 20000; i++) {
    const dpr = [1, 1.25, 1.5, 1.75, 2][i % 5];
    const [bw, bh] = i < sizes.length * 50 ? sizes[i % sizes.length] : [3 + 400 * r(), 3 + 300 * r()];
    const w = bw / dpr, h = bh / dpr;
    const aspect = [9 / 16, 16 / 9, 32 / 9, 21 / 9, 1, 0][i % 6];
    const p = containRect(w, h, aspect, aspect ? 1 : 0);
    // The overlay's inset rule (CaptionOverlay measure()).
    const inset = Math.min(38, h * .1), bottom = rest(h);
    const a = safeRect(p, Math.max(4, inset - p.top), Math.max(4, bottom - (h - p.top - p.height)));
    const d = { width: r() * 1.4, place: { x: r(), y: r() }, size: .5 + r() * 2.5, maxLines: 1 + i % 3 };
    const b = layout(a, p.height, d);
    for (const v of Object.values(b)) assert.ok(typeof v === 'boolean' || Number.isFinite(v), 'finite layout ' + JSON.stringify(b));
    if (a.width < 44 || a.height < 22) { assert.equal(b.visible, false); continue; }
    assert.ok(b.visible && b.font >= 11 && b.lines >= 1);
    assert.ok(inside(b, p) && inside(b, a), JSON.stringify({ w, h, aspect, a, b }));
    // Up over the controls it stays in the picture's frame and clears them where it can.
    const up = lift(b, h);
    assert.ok(up >= 0 && b.top - up >= -1e-6);
    if (b.top - up > 1e-6) assert.ok(b.top + b.height - up <= h - Math.min(58, h * .54) + 1e-6);
    // A drag far outside and a resize from each grip still land inside.
    const moved = layout(a, p.height, { ...d, place: reposition(a, b, (r() - .5) * 1e5, (r() - .5) * 1e5, d.place) });
    assert.ok(inside(moved, p));
    const grip = (['nw', 'ne', 'sw', 'se', 'w', 'e'] as const)[i % 6];
    const resized = layout(a, p.height, resize(a, p.height, d, grip, (r() - .5) * 4000, (r() - .5) * 4000));
    assert.ok(inside(resized, p));
  }
});
test('G4 • corner and side resize',()=>{
  const b=layout(safe,720,desired);
  for(const grip of ['nw','sw','ne','se','w','e'] as const){
    for(const dx of [-5000,-35,30,5000]){
      const d=resize(safe,720,desired,grip,dx,dx);
      const c=layout(safe,720,d);
      assert.ok(Math.abs((grip.includes('w')?b.left+b.width-c.left-c.width:b.left-c.left))<1e-5);
      assert.ok(Math.abs((grip.includes('n')?b.top+b.height-c.top-c.height:b.top-c.top))<1e-5);
      if(grip.length===1) assert.equal(d.size,1);
    }
  }
});

test('U2 • handles stay in picture before and after gestures, including tiny tiles',()=>{
  let seed=0xcc012345;
  const next=()=> (seed=(Math.imul(seed,1664525)+1013904223)>>>0)/4294967296;
  const grips=['nw','ne','w','e','sw','se'] as const;
  for(let i=0;i<20000;i++){
    const width=[0,43,44,45,240*next(),3840*next()][i%6];
    const height=[0,21,22,23,135*next(),2160*next()][i%6];
    const area={left:17,top:11,width,height};
    const d={...desired,place:{x:next(),y:next()},size:.5+2.5*next(),width:next(),maxLines:1+i%3};
    const first=layout(area,height,d);
    if(i%6===0)assert.equal(first.visible,false);
    if(i%6===2)assert.deepEqual([first.visible,first.width,first.height],[true,44,22]);
    if(!first.visible)continue;
    const shift=()=> (next()-.5)*10000;
    const moved={...d,place:reposition(area,first,shift(),shift(),d.place)};
    const resized=resize(area,height,moved,grips[Math.floor(next()*6)],shift(),shift());
    for(const b of [first,layout(area,height,moved),layout(area,height,resized)]){
      assert.ok(b.visible && b.font>=11 && b.lines>=1);
      const right=b.left+b.width,bottom=b.top+b.height;
      assert.ok(b.left>=area.left-1e-6 && b.top>=area.top-1e-6);
      assert.ok(right<=area.left+width+1e-6 && bottom<=area.top+height+1e-6);
      for(const grip of grips){
        const x=grip.endsWith('w')?b.left:right-16;
        const y=grip.length===1?b.top+b.height/2-8:grip.startsWith('n')?b.top:bottom-16;
        assert.ok(x>=b.left && y>=b.top && x+16<=right+1e-6 && y+16<=bottom+1e-6);
      }
    }
  }
});
test('V118-37 a dragged box snaps to the edges and the middle',()=>{
  const a={left:10,top:20,width:1000,height:500}, b={width:600,height:60} as Parameters<typeof snap>[1]; // 400 and 440 px of room
  const at=(x:number,y:number)=>snap(a,b,{x:x/400,y:y/440});
  assert.deepEqual(at(211,209),{place:{x:.5,y:.5},x:.5,y:.5});
  assert.deepEqual(at(11,429),{place:{x:0,y:1},x:0,y:1});
  assert.deepEqual(at(213,13),{place:{x:213/400,y:13/440},x:undefined,y:undefined});
  assert.deepEqual(snap(a,{...b,width:1000},{x:.3,y:.3}).place,{x:.3,y:.3},'as wide as the area: nothing to snap');
  const tight=[0,.1,.25,.4,.5,.75,1].map(x=>snap(a,{...b,width:970},{x,y:.3}).x);
  assert.deepEqual(tight,[0,0,undefined,.5,.5,undefined,1],'a little room still has free places');
});
test('V118-39 low in small windows, over the controls only while they show',()=>{
  // The owner's window: a picture 373 px high, captions 57 px. It kept 88 px free.
  assert.ok(rest(373) < 18 && rest(373) > 6); assert.equal(rest(2000),40);
  const low={top:373-rest(373)-57,height:57};
  assert.ok(Math.abs(low.top+low.height-lift(low,373)-(373-58))<1e-9);
  assert.equal(lift({top:100,height:57},373),0,'higher up it stays');
});
test('V118-47 only a drag that takes the lower edge along starts over the controls',()=>{
  assert.deepEqual((['move','sw','se','w','e','nw','ne'] as const).map(pullsUp),[true,true,true,false,false,false,false]);
  // The others leave the lower edge, and with it the place at the bottom, alone.
  const low={place:{x:.5,y:1},width:.5,size:1,maxLines:2};
  for(const grip of ['w','e','nw','ne'] as const) assert.ok(Math.abs(resize(safe,600,low,grip,20,-10).place.y-1)<1e-9,grip);
});
