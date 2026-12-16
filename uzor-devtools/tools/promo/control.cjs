#!/usr/bin/env node
// Local line protocol. Only the caller chooses the output root, never a request.
'use strict';
const fs = require('node:fs');
const path = require('node:path');
const readline = require('node:readline');
const {compose,controls,settings,processMix,RATE,names,buses} = require('./sound.cjs');
const {plan,analyse,lanes} = require('./clock.cjs');

function edit(object, key, value) {
  const keys = key.split('.');
  if (!keys.length || keys.some(k => !/^[a-zA-Z0-9]+$/.test(k))) throw Error('Invalid path');
  for (const k of keys.slice(0,-1)) {
    if (!object || !Object.hasOwn(object,k)) throw Error('Unknown field '+k);
    object = object[k];
  }
  const last = keys.at(-1);
  const layer = /^cues\.\d+\.layers\.\d+\.(param|bind|gain|spin|x|y|opacity|scale)$/.test(key);
  const channel = /^rides\.[a-z]+$/.test(key) && names.includes(last);
  if (!Object.hasOwn(object,last) && !layer && !channel && !/^cues\.\d+\.fade$/.test(key))
    throw Error('Unknown field '+key);
  if ((layer || channel) && value === null) {
    delete object[last];
    return;
  }
  if (Array.isArray(object) && !/^\d+$/.test(last)) throw Error('Expected array index');
  object[last] = value;
}

function session(score, root) {
  let p = plan(score), revision = 0, cached, take = 0;
  function mix() {
    if (!cached) {
      const result = compose(p);
      cached = {...result,...analyse(p,result.master)};
    }
    return cached;
  }
  function position(frame) {
    if (!Number.isInteger(frame) || frame < 0 || frame >= p.frames) throw Error('Frame outside score');
    const sample = frame*RATE/p.score.fps;
    const beat = p.beatAt(sample), nearest = Math.round(beat);
    return {frame,sample,beat,nearest,nearestFrame:p.frame(nearest),
      cue:p.cues.findLastIndex(c=>c.frame<=frame)};
  }
  function output(label) {
    if (!root) throw Error('Set an output root at launch');
    const dir = path.join(root,label+'-'+revision+'-'+(++take));
    fs.mkdirSync(dir);
    fs.writeFileSync(path.join(dir,'score.json'),JSON.stringify(p.score,null,2)+'\n',{flag:'wx'});
    return dir;
  }
  function apply(req) {
    switch (req.op) {
      case 'describe': return {version:1,controls,signals:lanes,buses,
        widgets:['coil','weave','lattice','meter','fader','dial','pads'],
        ops:['describe','get','notes','inspect','snap','pin','set','preview','save']};
      case 'get': return {score:p.score, cues:p.cues, samples:p.samples, frames:p.frames};
      case 'notes': return mix().notes;
      case 'snap': {
        if (req.beat === undefined) return position(req.frame);
        if (!Number.isFinite(req.beat) || req.beat < 0 || req.beat >= p.score.bars*4)
          throw Error('Beat outside score');
        if (p.at(req.beat) >= p.samples) throw Error('Beat outside film');
        return {beat:req.beat, frame:Math.min(p.frames-1,p.frame(req.beat)), sample:p.at(req.beat)};
      }
      case 'inspect': {
        const pos = position(req.frame), data = mix();
        const hop = RATE/p.score.fps;
        const gain = settings(p.score,'mix');
        for (const [channel,ride] of Object.entries(p.automation)) gain[channel] *= ride(pos.sample);
        return {...pos, signals:data.signals[pos.frame],levels:data.levels[pos.frame],peak:data.peak,gain,
          reductionDb:data.reduction[pos.frame],layers:p.score.cues[pos.cue].layers,
          notes:data.notes.filter(n=>p.at(n[0]) >= pos.sample && p.at(n[0]) < pos.sample+hop)};
      }
      case 'set': case 'pin': {
        if (req.revision !== revision) throw Error('Stale revision');
        const next = structuredClone(p.score);
        if (req.op === 'pin') {
          if (!Number.isInteger(req.beat) || req.beat <= 0 || req.beat >= next.bars*4)
            throw Error('Pin an interior beat');
          next.anchors = (next.anchors || []).filter(a=>a.beat!==req.beat);
          if (req.frame !== null) next.anchors.push({beat:req.beat,frame:req.frame});
          next.anchors.sort((a,b)=>a.beat-b.beat);
        } else {
          for (const group of Object.keys(controls)) next[group]=settings(next,group);
          next.transpose ??= 0;
          next.anchors ??= [];
          next.rides ??= {};
          if (!req.values || typeof req.values !== 'object' || Array.isArray(req.values) || !Object.keys(req.values).length)
            throw Error('Missing values');
          for (const [k,v] of Object.entries(req.values)) {
            if (k.startsWith('notes.') && next.notes === undefined) next.notes=structuredClone(mix().notes);
            if (k === 'notes') {
              if (v === null) delete next.notes;
              else next.notes = v;
            } else edit(next,k,v);
          }
        }
        p = plan(next);
        cached = undefined;
        revision++;
        return {frames:p.frames,cues:p.cues};
      }
      case 'save': return {dir:output('project')};
      case 'preview': {
        const from = position(req.frame), count = req.frames ?? p.score.fps*2;
        if (!Number.isInteger(count) || count<1 || count>p.score.fps*12 ||
            from.frame+count>p.frames) throw Error('Choose a range up to 12 seconds inside the film');
        if (req.solo && !names.includes(req.solo)) throw Error('Unknown stem');
        const data = mix();
        const {master:pcm,levels} = req.solo ? processMix(p,data.stems,req.solo) : data;
        const signals = req.solo ? analyse(p,pcm).signals : data.signals;
        const paint = require('./stage.cjs').stage(p,signals,levels);
        const dir=output('preview');
        const endSample = from.sample+count*RATE/p.score.fps;
        require('./render.cjs').writeWav(path.join(dir,'listen.wav'),pcm.subarray(2*from.sample,2*endSample));
        const frames=[];
        for (let k=0;k<Math.min(6,count);k++) {
          const i=from.frame+Math.round(k*(count-1)/Math.max(1,Math.min(6,count)-1));
          frames.push(i);
          fs.writeFileSync(path.join(dir,i+'.png'),paint(i).toBuffer('image/png'),{flag:'wx'});
        }
        return {dir,frames,startSample:from.sample,endSample,signals:signals.slice(from.frame,from.frame+count),
          levels:levels.slice(from.frame,from.frame+count)};
      }
      default: throw Error('Unknown operation');
    }
  }
  return req => {
    try {
      const result=apply(req);
      return {ok:true,revision,result};
    } catch (e) { return {ok:false,revision,error:e.message}; }
  };
}
module.exports = {session};
if (require.main === module) {
  const [, , file,root] = process.argv;
  const call = session(JSON.parse(fs.readFileSync(file,'utf8')),root);
  const input = readline.createInterface({input:process.stdin,crlfDelay:Infinity});
  input.on('line',line=>{
    let request;
    try { request = JSON.parse(line); } catch { request={}; }
    process.stdout.write(JSON.stringify(call(request))+'\n');
  });
}
