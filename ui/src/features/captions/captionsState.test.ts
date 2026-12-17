import {test} from 'node:test';
import assert from 'node:assert/strict';
import type {CaptionEvent,CaptionFeed} from './contract.ts';
import {session} from './captions.svelte.ts';
import {scripts} from './fakeScripts.ts';

function fixture(){
  let live=0,opens=0,now=2;
  let sink!:Parameters<CaptionFeed['open']>[2];
  const feed:CaptionFeed={open(_id,_request,s){sink=s;opens++;live++;return ()=>{live--;};},
    capabilities:()=>({languages:['en'],native:false,onDevice:true,translateToEnglish:false})};
  let value='';
  const state=session(feed,'a',()=>now,text=>value=text,()=>{});
  const request={source:'auto',spoken:'auto',show:'original'} as const;
  const send=(patch:Partial<CaptionEvent>={})=>sink.event({tile:'a',generation:1,cue:1,revision:1,kind:'final',start:1,end:3,text:'one',source:'native',...patch});
  return {state,request,send,get value(){return value;},get sink(){return sink;},time(t:number){now=t;state.tick();},counts:()=>[live,opens]};
}
test('S1 S2 S3 S4 • ordering and media time',()=>{
  const f=fixture();f.state.sync(f.request);f.send({kind:'partial',revision:2});
  f.send({revision:1,text:'old'});f.send({revision:2,text:'duplicate'});f.send({tile:'b',text:'foreign'});
  assert.equal(f.value,'one');
  f.send({text:'final',revision:3});f.time(4.49);assert.equal(f.value,'final');f.time(4.51);assert.equal(f.value,'');
  f.time(2);
  for(let i=2;i<7;i++)f.send({cue:i,text:String(i)});
  f.send({cue:4,revision:8});assert.equal(f.value,'6');
  f.send({generation:2,text:'next',start:3,end:5});assert.equal(f.value,'');
  f.send({cue:20});f.time(3);assert.equal(f.value,'next');
  f.send({generation:2,cue:2,kind:'partial',text:'now',start:3,end:4});
  assert.equal(f.value,'now'); f.time(4.01);assert.equal(f.value,'');
});
test('S5 S6 S7 S8 • subscription isolation and cleanup',()=>{
  const a=fixture(),b=fixture();
  a.state.sync(null);assert.deepEqual(a.counts(),[0,0]);
  a.state.sync(a.request);a.state.sync({...a.request});assert.deepEqual(a.counts(),[1,1]);
  const stale=a.sink;
  a.state.sync({...a.request,spoken:'fr'});assert.deepEqual(a.counts(),[1,2]);
  stale.event({} as CaptionEvent);assert.equal(a.value,'');
  b.state.sync(b.request);b.send();a.state.sync(null);
  assert.deepEqual(a.counts(),[0,2]);assert.equal(b.value,'one');b.state.sync(null);
});
test('F1 • scripts include disorder, unavailable, five finals and multiple languages',()=>{
  const events=scripts.flatMap(s=>s.events ?? []);
  assert.ok(scripts.some(s=>s.status?.state==='unavailable'));
  assert.ok(scripts.some(s=>s.events?.length===5));
  assert.ok(events.some(e=>e.generation>1));
  for(const tag of ['ko','ar','ja','zh','en'])assert.ok(events.some(e=>e.spoken===tag));
});
