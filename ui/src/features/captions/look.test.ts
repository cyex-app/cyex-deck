import assert from 'node:assert/strict';
import {test} from 'node:test';
import {boxChange,boxOf,stroke,defaults,resolveLook,draft} from './look.ts';

test('S9 • missing keys follow global changes',()=>{
  const local={size:2,backOpacity:0};
  const global={...defaults,width:.35};
  assert.equal(resolveLook(global,local).width,.35);
  assert.equal(resolveLook(global,local).backOpacity,0);
  assert.equal(resolveLook(global,local).size,2);
  assert.deepEqual(resolveLook(global,null),global);
});
test('S10 • one commit after a run, none on cancel',()=>{
  const writes:number[]=[];
  const d=draft<number>(n=>writes.push(n));
  d.set(1);d.set(2);d.set(3);assert.deepEqual(writes,[]);
  d.finish();d.finish();d.set(10);d.cancel();d.finish();
  assert.deepEqual(writes,[3]);
});

// The owner's default (2026/12/22): white text with a black outline, the box only on request.
test('B1 no box by default, one press puts it there and takes it away',()=>{
  assert.deepEqual([defaults.color,defaults.outline,boxOf(defaults)],['#ffffff','thick','off']);
  for(const box of ['adaptive','solid','custom'] as const){
    const on={...defaults,...boxChange(defaults,box)};
    assert.equal(boxOf(on),box);
    assert.ok(on.backOpacity>.5);
    assert.deepEqual({...on,...boxChange(on,'off')},defaults);
  }
  assert.equal(boxChange({...defaults,backOpacity:.4},'solid').backOpacity,.4,'an own opacity stays');
});
test('B2 the outline grows with the text',()=>{
  assert.equal(stroke('none',40),0);
  assert.equal(stroke('thick',10),2);
  assert.ok(stroke('thick',40)>5 && stroke('thin',40)<stroke('thick',40));
});
