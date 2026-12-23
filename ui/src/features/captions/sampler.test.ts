import assert from 'node:assert/strict';
import {test} from 'node:test';
import {region,sample,eligible} from './sampler.ts';

test('K4 K5 • region, gates, cancellation and failure',()=>{
  assert.deepEqual(region({left:50,top:10,width:100,height:50},{left:60,top:20,width:50,height:10},1000,500),[100,100,500,100]);
  const on={enabled:true,text:true,visible:true,paused:false};
  for(const key of Object.keys(on))assert.equal(eligible({...on,[key]:key==='paused'}),false);
  assert.ok(eligible(on));
  let count=0,wait=0;
  const clock=(fn:()=>void,ms:number)=>{count++;wait=ms;return ()=>{count--;};};
  const stop=sample(()=>.5,()=>{},clock);
  assert.ok(wait>=500);stop();assert.equal(count,0);
  let opacity=0;
  sample(()=>{throw Error('tainted');},v=>opacity=v,clock);
  assert.equal(opacity,1);assert.equal(count,0);
});
