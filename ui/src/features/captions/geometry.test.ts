import { test } from 'node:test';
import assert from 'node:assert/strict';
import { containRect } from '../player/videoRect.ts';
import { layout, safeRect, resize, vertical, reposition } from './geometry.ts';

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
