'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const {plan,analyse} = require('./clock.cjs');
const {compose,processMix,sequence,names} = require('./sound.cjs');
const {session} = require('./control.cjs');
const {stage} = require('./stage.cjs');
const project = require('./orbit.json');

function score(fields={}) {
  return {...structuredClone(project),width:384,height:216,bpm:120,bars:1,
    cues:[{beat:0,palette:project.cues[0].palette,layers:[{kind:'fader',param:'mix.bass'}]}],
    ...fields};
}
const power = pcm=>pcm.reduce((s,v)=>s+v*v,0);
const samples = a=>Buffer.from(a.buffer,a.byteOffset,a.byteLength);

test('clock rounds absolute positions, maps both ways, and pins interior beats',()=>{
  const p=plan(project);
  assert.equal(p.frames,900);
  assert.equal(p.samples,1440000);
  assert.equal(p.at(4),90000);
  assert.equal(p.frame(4),56);
  assert.equal(p.frame(44),619);
  const a=plan(score({anchors:[{beat:1,frame:19}]}));
  assert.equal(a.at(1),19*1600);
  assert.equal(a.frame(1),19);
  assert.equal(a.at(2.5),63200);
  for (const b of [0,0.3,1,1.5,2.77,3,4]) assert.ok(Math.abs(a.beatAt(a.exact(b))-b)<1e-10);
  assert.throws(()=>plan(score({anchors:[{beat:1,frame:19},{beat:2,frame:15}]})));
  assert.throws(()=>plan(score({fps:1,bpm:240,cues:[score().cues[0],{...score().cues[0],beat:3}]})),/outside film/);
});

test('same score produces identical stereo samples and editable lead notes',()=>{
  const p=plan(score()), a=compose(p), b=compose(p);
  assert.equal(a.master.length,192000);
  assert.ok(samples(a.master).equals(samples(b.master)));
  const notes=structuredClone(a.notes);
  notes[0][1]++;
  const c=compose(plan(score({notes})));
  assert.ok(!samples(c.master).equals(samples(a.master)));
  assert.ok(samples(a.stems.drums).equals(samples(c.stems.drums)));
  const shifted=sequence(plan(score({tone:{tuning:-25}})));
  assert.ok(!samples(a.stems.lead).equals(samples(shifted.stems.lead)));
});

test('solo and stereo linked compression respond to the actual mix',()=>{
  const p=plan(score({compressor:{ratio:1}})), {stems,master,reduction}=compose(p);
  assert.ok(reduction.every(x=>x===0));
  const compressed=processMix(plan(score({compressor:{ratio:8,threshold:-26}})),stems);
  assert.ok(compressed.reduction.some(x=>x>6));
  assert.ok(power(master)>power(compressed.master));
  const solo=processMix(p,stems,'lead');
  const muted=processMix(plan(score({compressor:{ratio:1},
    mix:Object.fromEntries(names.map(k=>[k,k==='lead'?p.score.mix.lead:0]))})),stems);
  assert.ok(samples(solo.master).equals(samples(muted.master)));
  assert.ok(power(solo.master)>0);
});

test('stereo analysis keeps anti-phase energy and locates the first attack',()=>{
  const p=plan(score());
  const pcm=new Float32Array(p.samples*2);
  for(let i=1600;i<3200;i++){
    pcm[2*i]=Math.sin(i*Math.PI/240)*0.4;
    pcm[2*i+1]=-pcm[2*i];
  }
  const {signals}=analyse(p,pcm);
  assert.equal(signals.length,p.frames);
  assert.deepEqual(signals[0],[0,0,0,0,0]);
  assert.ok(signals[1][0]>signals[1][2] && signals[1][3]>0);
  assert.ok(signals.at(-1)[4]<0.001);
  assert.throws(()=>analyse(p,pcm.subarray(0,200)),/length/);
  pcm[88]=NaN;
  assert.throws(()=>analyse(p,pcm),/Nonfinite/);
});

test('all parts have independent post-fader meters and solo excludes the other buses',()=>{
  const p=plan(score()), {stems}=sequence(p);
  const {levels}=processMix(p,stems,'lead');
  assert.ok(levels.some(row=>row[3]>0));
  assert.ok(levels.every(row=>row.length===6 && !row[0] && !row[1] && !row[2] && !row[4]));
  const q=plan(require('./console.json'));
  const signals=Array(q.frames).fill([0,0,0,0,0]);
  assert.throws(()=>stage(q,signals),/synthesized/);
  const meters=Array(q.frames).fill([0,0,0,0,0,0]);
  const draw=stage(q,signals,meters);
  const off=draw(0).toBuffer('image/png');
  meters[0]=[0,0,0,1,0,0];
  assert.ok(!off.equals(draw(0).toBuffer('image/png')));
});

test('gain automation changes both stereo audio and a parameter-bound widget',()=>{
  const base=plan(score()), a=plan(score({rides:{bass:[[0,0],[1,0],[3,1]]}}));
  assert.equal(a.automation.bass(48000),0.5);
  assert.equal(a.automation.bass(0),0);
  assert.equal(a.automation.bass(90000),1);
  const {stems}=sequence(base);
  const on=processMix(base,stems,'bass'), ride=processMix(a,stems,'bass');
  assert.ok(power(on.master.subarray(0,48000))>0);
  assert.equal(power(ride.master.subarray(0,48000)),0);
  const silence=analyse(a,new Float32Array(a.samples*2)).signals;
  const render=stage(a,silence),plain=stage(base,silence);
  const initial=render(0).toBuffer('image/png');
  assert.ok(!initial.equals(plain(0).toBuffer('image/png')));
  assert.ok(render(55).toBuffer('image/png').equals(plain(55).toBuffer('image/png')));
  assert.ok(render(0).toBuffer('image/png').equals(initial));
  assert.throws(()=>render(a.frames),/outside/);
});

test('audio bindings change rendered pixels at fixed time, with deterministic dissolve and seek',()=>{
  const cue={...score().cues[0],layers:[{kind:'dial',bind:['hit','mid','high','level']}]};
  const p=plan(score({cues:[cue,{...cue,beat:1,fade:1,palette:project.cues[1].palette}]}));
  const quiet=Array(p.frames).fill([0,0,0,0,0]),hit=quiet.slice();
  hit[22]=[0,0,0,1,0];
  const draw=stage(p,hit), snapshot=draw(22).toBuffer('image/png');
  assert.ok(!snapshot.equals(stage(p,quiet)(22).toBuffer('image/png')));
  draw(52);draw(0);
  assert.ok(snapshot.equals(draw(22).toBuffer('image/png')));
});

test('protocol validates a batch atomically, rejects stale writes and accepts score edits',()=>{
  const call=session(score());
  assert.equal(call({op:'pin',revision:0,beat:2,frame:33}).revision,1);
  assert.equal(call({op:'snap',beat:2}).result.frame,33);
  assert.equal(call({op:'snap',frame:33}).result.beat,2);
  for (const values of [{'mix.bass':0,'tone.noSuchKnob':0},{'cues.0.layers.0.param':'compressor.unknown'},
      {'notes.0.1':120},{'rides.bass':[[1,0],[1,1]]},{'__proto__.test':1},{param:'mix.bass'},{'cues.length':0}]) {
    const r=call({op:'set',revision:1,values});
    assert.ok(!r.ok && r.revision===1);
  }
  assert.equal(call({op:'get'}).result.score.mix.bass,0.96);
  assert.equal(call({op:'pin',revision:0,beat:2,frame:30}).ok,false);
  const edit=call({op:'set',revision:1,values:{'notes.0.1':69,'cues.0.layers.0.param':null,'rides.bass':[[0,0.5],[3,1]]}});
  assert.equal(edit.revision,2);
  const inspect=call({op:'inspect',frame:0}).result;
  assert.equal(inspect.notes[0][1],69);
  assert.equal(inspect.layers[0].param,undefined);
  assert.equal(inspect.gain.bass,0.48);
  assert.equal(call({op:'preview',frame:0,frames:5000}).ok,false);
  assert.equal(call({op:'pin',revision:2,beat:2,frame:null}).revision,3);
  assert.equal(call({op:'snap',beat:2}).result.frame,30);
});

const engine=require('../../../uzor-framework/js/performance.cjs');
const {dispatch,connect}=require('./live.cjs');
const action=(beat,action,value,key)=>({beat,action,value,...(key?{key}:{})});
const setup=(events=[],objects=[])=>score({performance:{events,objects}});
const silent=p=>stage(p,Array(p.frames).fill([0,0,0,0,0]),Array(p.frames).fill([0,0,0,0,0,0]));

test('rhythm functions rotate, accept accents and cannot run arbitrary code',()=>{
  const {pattern}=engine;
  assert.equal(pattern('euclid(5,2)').reduce((a,b)=>a+b),5);
  assert.equal(pattern('euclid(5,2)')[2],1);
  assert.equal(pattern('euclid(0)').join(''),'0000000000000000');
  assert.equal(pattern('mask(..X.....x.......)').join(''),'0020000010000000');
  assert.equal(pattern(' every(4, 1) ').join(''),'0100010001000100');
  for(const expr of ['every(0)','euclid(17)','mask(x)','euclid(1,16)','every(2);process.exit()'])
    assert.throws(()=>pattern(expr));
  assert.throws(()=>plan(setup([action(.12,'pattern','euclid(0)','clap')])),/sixteenth/);
});

test('audio follows drum cells, bypass, stereo width, automation and gesture onset',()=>{
  const silentDrums=engine.catalogue.tracks.map(key=>action(0,'pattern','euclid(0)',key));
  const p=plan(setup(silentDrums)),{stems}=sequence(p);
  assert.equal(power(stems.drums),0);
  const a=plan(setup([...silentDrums,action(1,'pattern','every(4)','kick')]));
  const hit=sequence(a);
  assert.equal(power(hit.stems.drums.subarray(0,48000)),0);
  assert.ok(power(hit.stems.drums.subarray(48000,53000))>0);
  assert.ok(samples(stems.lead).equals(samples(hit.stems.lead)));
  const plain=processMix(p,stems);
  const wide=plan(setup([action(0,'knob',0,'width')]));
  const mono=processMix(wide,stems);
  assert.ok(mono.master.every((x,i)=>i%2===0||x===mono.master[i-1]));
  const off=plan(setup([action(0,'knob',8,'bass'),action(0,'power',false)]));
  assert.ok(samples(plain.master).equals(samples(processMix(off,stems).master)));
  const shifted=plan(engine.atFrame(p,32,{action:'fader',key:'bass',value:0}));
  const muted=processMix(shifted,stems,'bass').master;
  const before=processMix(p,stems,'bass').master;
  assert.ok(samples(muted.subarray(0,31*3200)).equals(samples(before.subarray(0,31*3200))));
  assert.ok(power(before.subarray(32*3200))>0);
  assert.equal(power(muted.subarray(32*3200)),0);
  assert.equal(shifted.performance.at(32).faders.bass,0);
});

test('same-frame device cuts, modal shade, swipe and cells share the controller',()=>{
  const call=session(setup([action(0,'view','phone'),action(0,'open','window')]));
  const at=()=>call({op:'surface',frame:0}).result;
  assert.ok(at().targets.some(t=>t.id==='surface.window'));
  const swipe=(direction,revision)=>call({op:'swipe',direction,frame:0,revision});
  const press=(id,revision,value)=>call({op:'press',id,revision,frame:0,value});
  assert.equal(swipe('down',0).revision,1);
  assert.ok(!at().targets.some(t=>t.id==='surface.window'));
  assert.ok(!press('open.drums',1).ok);
  assert.ok(press('rotate',1).ok);
  assert.ok(press('airplane',2).ok);
  assert.ok(at().state.rotate && !at().state.wireless);
  assert.ok(swipe('up',3).ok);
  assert.ok(swipe('left',4).ok);
  assert.equal(at().state.open,'amp');
  assert.ok(press('knob.bass',5,4).ok);
  assert.equal(at().state.amp.bass,4);
  assert.ok(swipe('left',6).ok);
  assert.equal(at().targets.filter(t=>t.id.startsWith('cell.')).length,64);
  assert.ok(press('cell.hat.3',7,2).ok);
  assert.equal(at().state.cells[2][3],2);
  assert.ok(!swipe('up',7).ok);
  assert.ok(swipe('up',8).ok);
  assert.equal(at().state.open,'recent');
  const q=plan({...setup([action(1,'view','code')]),bpm:128});
  const edited=engine.atFrame(q,q.frame(1),{action:'view',value:'art'});
  assert.equal(edited.performance.events.length,1);
  assert.equal(plan(edited).performance.at(q.frame(1)).view,'art');
});

test('scene cues reproduce conversation, transport, cropped media, position, pointer and a timer after seeking',()=>{
  const p=plan(setup([action(0,'view','empty'),action(0,'background','mesh'),
    action(0,'pointer',[.2,.3,false]),action(.25,'receive','Here','chat'),
    action(1,'pointer',[.8,.7,true]),action(1,'running',false,'time'),action(1,'heart',true,'post'),
    action(1.5,'send','Yes','chat'),action(2,'place',[.8,.5,.5],'chat'),action(2,'running',true,'time')],
    [{id:'chat',kind:'chat',pos:[.2,.5,1]},{id:'time',kind:'timer',seconds:10},
     {id:'post',kind:'post',text:'Hi',end:3},{id:'crop',kind:'panel',crop:[.5,0,.5,1]}]));
  const draw=silent(p),{createCanvas}=require('@napi-rs/canvas');
  const frame=createCanvas(384,216),ctx=frame.getContext('2d');
  ctx.fillStyle='#3366cc';ctx.fillRect(192,0,192,216);
  const snap=draw(15,frame).toBuffer('image/png');
  const at=draw.state;
  assert.equal(at.objects[0].messages.length,1);
  assert.equal(at.objects[0].typing,'send');
  assert.deepEqual(at.objects[0].pos,[.5,.5,.75]);
  assert.equal(at.objects[1].left,9.5);
  assert.ok(at.objects[2].heart && at.pointer.click);
  assert.ok(!snap.equals(draw(15).toBuffer('image/png')));
  draw(45,frame);
  assert.equal(draw.state.objects.length,3);
  assert.equal(draw.state.objects[0].messages[1].text,'Yes');
  assert.equal(draw.state.objects[1].left,9);
  draw(0);assert.ok(snap.equals(draw(15,frame).toBuffer('image/png')));
});

test('object routing is transactional and captures the actual hit location',()=>{
  const call=session(score());
  const objects=[{id:'dm',kind:'chat',pulse:0,pos:[.2,.5,.75]},
    {id:'line',kind:'timeline',pulse:0,pos:[.55,.82,.8]},
    {id:'desk',kind:'mixer',pulse:0,pos:[.84,.34,.8]}];
  assert.ok(call({op:'arrange',objects,revision:0}).ok);
  const edit=(events,revision=1)=>call({op:'perform',events,revision});
  for(const entry of [action(0,'send','test','missing'),action(0,'share',true,'dm'),
     action(0,'pointer',[0,-2,true]),action(0,'place',[0,.2,0],'dm'),action(0,'background','bad')]){
    assert.ok(!edit([action(0,'view','empty'),entry]).ok);
    assert.equal(call({op:'get'}).revision,1);
  }
  assert.ok(edit([action(0,'view','empty'),action(0,'background','rack')]).ok);
  const press=(id,value,revision)=>call({op:'press',frame:10,revision,id,value,cursor:true});
  assert.ok(press('object.dm.send','Local only',2).ok);
  const surface=call({op:'surface',frame:10}).result;
  assert.equal(surface.state.objects[0].messages[0].text,'Local only');
  const [x,y,w,h]=surface.targets.find(t=>t.id==='object.dm.send').rect;
  assert.equal(surface.state.pointer.x,(x+w/2)/384);
  assert.equal(surface.state.pointer.y,(y+h/2)/216);
  assert.equal(press('object.line.transport.seek',42,3).result.frame,42);
  assert.ok(press('object.desk.fader.lead',.3,3).ok);
  assert.ok(press('object.line.view.drums',undefined,4).ok);
  assert.equal(call({op:'surface',frame:10}).result.state.view,'drums');
  assert.ok(!call({op:'arrange',revision:5,objects:[{id:'p',kind:'panel',crop:[.5,0,.7,1]}]}).ok);
  assert.ok(call({op:'arrange',revision:5,objects:objects.slice(1)}).ok);
  assert.equal(call({op:'get'}).result.score.performance.events.some(e=>e.key==='dm'),false);
});

test('directed live requests use named app widgets and two revisions, recording only screen points',async()=>{
  assert.throws(()=>connect(['--live','../unbound','1','1']));
  const call=session(setup([action(0,'view','art'),action(2,'view','amp')]));
  const sent=[];
  const link={request:async body=>{
    sent.push(body);
    return {ok:true,result:{revision:7,map:{viewport:[10,20,400,200],items:[['menu',200,110,20,20]]}}};
  }};
  const request={op:'live',frame:0,revision:0,action:'click',id:'menu',layout:7,move_ms:80,cursor:true};
  assert.ok(!(await dispatch(call,null,request)).ok);
  for(const field of [{revision:3},{id:''},{action:'unsupported'},{frame:45},{layout:0}]){
    assert.ok(!(await dispatch(call,link,{...request,...field})).ok);
  }
  assert.equal(sent.length,0);
  assert.ok(!(await dispatch(call,link,{...request,layout:6})).ok);
  assert.equal((await dispatch(call,link,request)).revision,1);
  assert.deepEqual(sent,[{op:'observe'},{op:'observe'},{op:'click',id:'menu',revision:7,move_ms:80}]);
  const pointer=call({op:'get'}).result.score.performance.events.find(e=>e.action==='pointer');
  assert.deepEqual(pointer.value,[.5,.5,true]);
  assert.ok(call({op:'arrange',revision:1,objects:[{id:'cover',kind:'caption',pulse:0}]}).ok);
  assert.ok(!(await dispatch(call,link,{...request,revision:2})).ok);
  assert.equal(sent.at(-1).op,'observe');
});

test('the starter replays every cut in both directions',()=>{
  const p=plan(require('./session.json')),draw=silent(p);
  const frames=[...new Set(p.score.performance.events.map(e=>p.frame(e.beat)))];
  const buffers=frames.map(f=>draw(f).toBuffer('image/png'));
  while(frames.length)assert.ok(buffers.pop().equals(draw(frames.pop()).toBuffer('image/png')));
});
