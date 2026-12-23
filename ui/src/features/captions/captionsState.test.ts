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

// Pass 6: on-device lines always arrive after the words. They were hidden once the picture had
// passed them, so in the app a caption was on screen 6 % of the time.
const heard = { source: 'onDevice', start: 1 } as const;
test('T1 an unfinished line shows although its words are over',()=>{
  const f=fixture();f.state.sync(f.request);
  f.time(5);f.send({...heard,kind:'partial',end:4.8,text:'I think'});
  assert.equal(f.value,'I','the last word may be half (V118-36)');
  f.time(5.71);assert.equal(f.value,'I think');
  f.time(6);f.send({...heard,kind:'partial',revision:2,end:5.9,text:'I think so'});
  f.time(9.9);assert.equal(f.value,'I think so');
  f.time(10.1);assert.equal(f.value,'','nothing more came: gone after 4 s');
});
test('T2 a finished line stays long enough to read, 2 to 6 s',()=>{
  for(const [text,stay] of [['Yes.',2],['x'.repeat(60),4],['x'.repeat(400),6]] as const){
    const f=fixture();f.state.sync(f.request);
    f.time(10);f.send({...heard,cue:text.length,end:9.8,text});
    f.time(10+stay-.05);assert.equal(f.value,text);
    f.time(10+stay+.05);assert.equal(f.value,'');
  }
});
test('T3 a finished line moves up while the next one is spoken',()=>{
  const f=fixture();f.state.sync(f.request);
  f.time(10);f.send({...heard,end:9.8,text:'x'.repeat(60)});
  f.time(10.04);f.send({...heard,cue:2,kind:'partial',start:9.9,end:10,text:'And'});
  f.time(10.8);assert.equal(f.value,'x'.repeat(60)+'\nAnd');
  f.time(13);f.send({...heard,cue:2,revision:2,kind:'partial',start:9.9,end:12.9,text:'And then'});
  f.time(14.1);assert.equal(f.value,'x'.repeat(60)+'\nAnd then','stays while the next one is spoken (V118-36)');
  f.send({...heard,cue:2,revision:3,start:9.9,end:14,text:'And then he left.'});
  f.time(14.2);f.send({...heard,cue:3,kind:'partial',start:14.1,end:14.2,text:'So'});
  f.time(15);assert.equal(f.value,'And then he left.\nSo','only the last finished line');
});
test('T4 a seek, an empty line and switching off leave nothing behind',()=>{
  const f=fixture();f.state.sync(f.request);
  f.time(10);f.send({...heard,start:8,end:9.8,text:'one two three'});
  f.time(3);assert.equal(f.value,'','back before it was said');
  f.time(10);f.send({...heard,cue:2,start:9.9,end:10,text:'four five'});
  f.time(50);f.send({...heard,generation:2,cue:3,kind:'partial',start:49,end:50,text:'new place'});
  f.time(50.8);
  assert.equal(f.value,'new place','no line from before the seek');
  f.send({...heard,generation:2,cue:3,revision:2,start:49,end:50,text:''});
  assert.equal(f.value,'');
  f.send({...heard,generation:2,cue:4,start:50,end:51,text:'last'});
  f.state.sync(null);assert.equal(f.value,'');
});
test('V118-46 paused, all of the line shows, also what comes after the pause',()=>{
  let paused=false,now=5,value='';
  let sink!:Parameters<CaptionFeed['open']>[2];
  const feed:CaptionFeed={open(_id,_request,s){sink=s;return ()=>{};},capabilities:()=>({languages:['en'],native:false,onDevice:true,translateToEnglish:true})};
  const s=session(feed,'a',()=>now,text=>value=text,()=>{},()=>paused);
  s.sync({source:'auto',spoken:'auto',show:'original'});
  const say=(revision:number,text:string,shown='en')=>sink.event({tile:'a',generation:1,cue:1,revision,kind:'partial',start:4,end:5,text,source:'onDevice',spoken:'es',shown});
  say(1,'he said that');assert.equal(value,'','one opinion only');
  paused=true;s.tick();assert.equal(value,'he said that');
  say(2,'he said this one');assert.equal(value,'he said this one');
  paused=false;now=5.1;
  say(3,'he said this one again');assert.equal(value,'he said this one','what showed stays');
});
