// Performance model. The same seek and gesture reducer runs in the desk,
// the renderer and the agent session. No DOM, device access or user code.
'use strict';
const catalogue = require('../../uzor/js/performance.cjs');
const {compileObjects,validateCue,arrange}=require('./scenery.cjs');
const {knobs,tracks,program,devices,apps,views,switches,actions} = catalogue;
const defaults = {view:'amp',open:'window',background:'clear',shade:false,rotate:false,brightness:1,
  wireless:true,airplane:false,focus:false,power:true};
function check(ok,why) { if(!ok) throw Error(why); }

// A closed grammar of pulse functions, rotated to the right by an offset.
// A dotted mask is a lossless editable representation of all 16 cells.
function pattern(expr) {
  check(typeof expr==='string' && expr.length<=96,'Expected a pulse function');
  const text=expr.replace(/\s/g,'');
  const mask=/^mask\(([.xX]{16})\)$/.exec(text);
  if(mask)return Array.from(mask[1],v=>v==='.'?0:v==='X'?2:1);
  const op=/^(every|euclid)\((\d{1,2})(?:,(\d{1,2}))?\)$/.exec(text);
  check(op,'Use every(interval,offset), euclid(count,offset) or mask(16 cells)');
  const n=+op[2], offset=+(op[3]||0);
  check(n<=16 && offset<16 && (n>0 || op[1]==='euclid'),'Pulse function out of range');
  return Array.from({length:16},(_,i)=>{
    const step=(16+i-offset)%16;
    return Number(op[1]==='every'?step%n===0:(step*n)%16<n);
  });
}
function validate(e,last) {
  check(e && actions.includes(e.action),'Unknown performance action');
  const {beat,action:a,value:v,key}=e;
  check(Number.isFinite(beat) && beat>=0 && beat<last,'Action outside performance');
  check(Object.keys(e).every(k=>['beat','action','value','key'].includes(k)),'Unknown event field');
  if(a==='place'||Object.hasOwn(catalogue.reactions,a))return validateCue(e);
  if(a==='fader'){
    check(catalogue.channels.includes(key)&&Number.isFinite(v)&&v>=0&&v<=2,'Invalid fader');
    return;
  }
  if(a==='pointer')check(Array.isArray(v)&&v.length===3&&typeof v[2]==='boolean'&&
    v.slice(0,2).every(t=>Number.isFinite(t)&&t>=0&&t<=1),'Invalid pointer');
  if(a==='background')check(catalogue.backgrounds.includes(v),'Unknown background');
  if(a!=='knob' && a!=='pattern') check(key===undefined,'Unexpected key');
  if(a==='view')check(views.includes(v),'Unknown view');
  if(a==='open')check([...apps,'home','recent'].includes(v),'Unknown surface');
  if(a==='brightness')check(Number.isFinite(v) && v>=0 && v<=1,'Invalid brightness');
  if(switches.includes(a))check(typeof v==='boolean','Expected a switch value');
  if(a==='knob'){
    check(typeof key==='string' && Object.hasOwn(knobs,key),'Unknown knob');
    const [lo,hi]=knobs[key];
    check(Number.isFinite(v) && v>=lo && v<=hi,'Knob out of range');
  }
  if(a==='pattern'){
    check(tracks.includes(key),'Unknown voice');
    pattern(v);
  }
}
function slot(e) { return e.action+'.'+(e.key||''); }
function record(score,edits) {
  check(Array.isArray(edits) && edits.length>0 && edits.length<=4096,'Empty or oversized edit');
  const events=[...(score.performance?.events||[])];
  for(const e of edits) {
    validate(e,score.bars*4);
    const i=events.findIndex(t=>t.beat===e.beat && slot(t)===slot(e));
    if(i>=0)events.splice(i,1);
    events.push({...e});
  }
  events.sort((a,b)=>a.beat-b.beat);
  const next=structuredClone(score);
  next.performance={...next.performance,events};
  return next;
}

function compile(p) {
  const spec=p.score.performance;
  if(spec===undefined)return null;
  check(spec && typeof spec==='object' && !Array.isArray(spec),'Invalid performance');
  check(Object.keys(spec).every(k=>['events','source','program','objects'].includes(k)),'Unknown performance field');
  const {events=[],source=[0,0,1,1],program:initial=program}=spec;
  check(Array.isArray(source) && source.length===4 && source.every(Number.isFinite) &&
    source[0]>=0 && source[1]>=0 && source[2]>0 && source[3]>0 &&
    source[0]+source[2]<=1 && source[1]+source[3]<=1,'Invalid capture region');
  check(Array.isArray(events) && events.length<=4096,'Invalid events');
  check(initial && typeof initial==='object' && !Array.isArray(initial) &&
    Object.keys(initial).every(k=>tracks.includes(k)),'Invalid rhythm program');
  const patterns=Object.fromEntries(tracks.map(k=>[k,[{beat:0,text:initial[k]??program[k],cells:pattern(initial[k]??program[k])}]]));
  const ramps=Object.fromEntries(Object.keys(knobs).map(k=>[k,[[0,knobs[k][2]]]]));
  const faders=Object.fromEntries(catalogue.channels.map(k=>[k,[[0,1]]]));
  const states=[{...defaults,sample:0,beat:0,lastApp:'window'}];
  let prev=-1;
  const seen=new Set();
  for(const e of events) {
    validate(e,p.score.bars*4);
    const {beat,action,key,value}=e, sample=p.at(beat);
    check(sample<p.samples && beat>=prev,'Events must advance inside film');
    const id=sample+':'+slot(e);
    check(!seen.has(id),'Duplicate automation key');
    seen.add(id);prev=beat;
    if(action==='place'||action==='pointer'||Object.hasOwn(catalogue.reactions,action))continue;
    if(action==='pattern'){
      check(Number.isInteger(beat*4),'Pattern edits use sixteenth notes');
      patterns[key].push({beat,text:value,cells:pattern(value)});
    } else if(action==='knob'||action==='fader'){
      const list=(action==='knob'?ramps:faders)[key];
      if(!sample)list.length=0;
      list.push([sample,value]);
    } else {
      const row={...states.at(-1),[action]:value,sample,beat};
      if(action==='open'){
        row.shade=false;
        if(apps.includes(value))row.lastApp=value;
      }
      if(action==='view')row.shade=false;
      if(action==='airplane' && value)row.wireless=false;
      if(action==='wireless' && value)row.airplane=false;
      states.push(row);
    }
  }
  const scenery=compileObjects(p,spec.objects===undefined?[]:spec.objects,events);
  const lookup=(list,x,get)=>{
    let a=0,b=list.length;
    while(b-a>1){
      const m=(a+b)>>1;
      if(get(list[m])<=x)a=m;else b=m;
    }
    return a;
  };
  const amp=(sample,table=ramps)=>{
    const values={};
    for(const [key,list] of Object.entries(table)){
      const i=lookup(list,sample,k=>k[0]),[x,v]=list[i],next=list[i+1];
      values[key]=next?v+(next[1]-v)*(sample-x)/(next[0]-x):v;
    }
    return values;
  };
  const rhythm=(key,beat)=>{
    const list=patterns[key];
    return list[lookup(list,beat,r=>r.beat)];
  };
  const stepCount=p.score.bars*16;
  const hits=Array.from({length:stepCount},(_,i)=>tracks.map(k=>rhythm(k,i/4).cells[i%16]));
  const stateAt=sample=>states[lookup(states,sample,r=>r.sample)];
  function at(frame) {
    check(Number.isInteger(frame) && frame>=0 && frame<p.frames,'Frame outside score');
    const hop=p.samples/p.frames,sample=frame*hop;
    const edge=sample+hop/2-1e-6;
    const step=Math.min(stepCount-1,Math.floor(p.beatAt(edge)*4));
    const si=lookup(states,edge,r=>r.sample),s=states[si];
    let before=si;
    while(before>0 && states[before].sample===s.sample)before--;
    const previous=states[before];
    const rows=tracks.map(k=>rhythm(k,step/4));
    const pulses=tracks.map((_,j)=>{
      let k=step;
      while(k>=0 && step-k<16 && !hits[k][j])k--;
      if(k<0 || !hits[k][j])return 0;
      return Math.exp(-Math.max(0,p.beatAt(sample)-k/4)*6)*(hits[k][j]===2?1:0.8);
    });
    return {...s,...scenery(frame),frame,fps:p.score.fps,beat:p.beatAt(sample),step:step%16,bar:Math.floor(step/16),
      entrance:s.sample>0 && (s.view!==previous.view || s.open!==previous.open),
      pull:s.sample>0 && s.shade!==previous.shade,
      program:rows.map(r=>r.text),cells:rows.map(r=>r.cells),pulses,amp:amp(sample),faders:amp(sample,faders),source,
      transition:Math.max(0,Math.min(1,(edge-s.sample)/(hop*p.score.fps*0.19)))};
  }
  return {at,amp,stateAt,hits,source,states,ramps,faders};
}

// Convert a control ID from a rendered hit map into an editable, replayable
// event. Point movement is converted into engineering units by the host.
function intent(state,id,value) {
  check(typeof id==='string','Missing target');
  const [action,key,index,...extra]=id.split('.');
  if(action==='object'){
    const obj=state.objects.find(o=>o.id===key);
    check(obj && index,'Object not visible');
    if(Object.hasOwn(catalogue.reactions,index))return {action:index,key,value:value??!obj[index]};
    if(index==='place')return {action:'place',key,value};
    return intent(state,[index,...extra].join('.'),value);
  }
  check(!extra.length,'Bad control ID');
  if(action==='cell'){
    const row=tracks.indexOf(key), i=+index;
    check(row>=0 && Number.isInteger(i) && i>=0 && i<16,'Invalid cell');
    const lane=state.cells[row].slice();
    lane[i]=value===undefined?(lane[i]?0:1):value;
    check([0,1,2].includes(lane[i]),'Cell velocity must be 0, 1 or 2');
    return {action:'pattern',key,value:'mask('+lane.map(n=>'.xX'[n]).join('')+')'};
  }
  if(action==='knob'||action==='pattern'||action==='fader')return {action,key,value};
  if(action==='view'||action==='open')return {action,value:key};
  if(action==='brightness')return {action,value};
  if(switches.includes(action))return {action,value:value??!state[action]};
  throw Error('Unsupported control');
}
function gesture(s,direction) {
  check(devices.includes(s.view),'Swipe requires a simulated device');
  if(direction==='down')return {action:'shade',value:true};
  if(direction==='up')return s.shade?{action:'shade',value:false}:{action:'open',value:s.open==='recent'?'home':'recent'};
  check(['left','right'].includes(direction) && !s.shade,'Cannot switch with this swipe');
  return {action:'open',value:apps[(apps.indexOf(s.lastApp)+(direction==='left'?1:apps.length-1))%apps.length]};
}
// If an authored cut is between frames, edit the cut that is actually
// visible. A new key just before it would otherwise be immediately hidden.
function atFrame(p,frame,event){
  const state=p.performance.at(frame);
  let beat=state.beat;
  for(const entry of p.score.performance.events||[]){
    if(slot(event)===slot(entry) && p.frame(entry.beat)===frame)beat=entry.beat;
  }
  if(event.action==='pattern')beat=(state.bar*16+state.step)/4;
  // A direct manipulation starts here. Preserve prior audio instead of
  // retroactively interpolating the entire lead-in to this gesture.
  const keys=[];
  if(frame>0 && ['knob','fader'].includes(event.action)){
    const prev=p.performance.at(frame-1);
    const value=(event.action==='knob'?prev.amp:prev.faders)[event.key];
    const list=p.score.performance.events||[];
    if(!list.some(k=>slot(k)===slot(event)&&p.frame(k.beat)===frame-1))
      keys.push({...event,value,beat:prev.beat});
  }
  keys.push({...event,beat});
  return record(p.score,keys);
}
module.exports={catalogue,compile,pattern,record,atFrame,intent,gesture,arrange};
