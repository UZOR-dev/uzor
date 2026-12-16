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
