'use strict';
const {RATE, controls, buses} = require('./sound.cjs');
const {compile} = require('../../../uzor-framework/js/performance.cjs');
const lanes = ['low','mid','high','hit','level'];

function range(value, lo, hi, name, integer = true) {
  if (!Number.isFinite(value) || (integer && !Number.isInteger(value)) || value < lo || value > hi)
    throw Error('Invalid ' + name);
}

function plan(score) {
  if (!score || score.version !== 1) throw Error('Expected score version 1');
  const {fps, bpm, bars, seed, width, height, cues, anchors = []} = score;
  range(fps, 1, 60, 'fps');
  range(bpm, 40, 240, 'bpm');
  range(bars, 1, 64, 'bars');
  range(seed, 0, 0xffffffff, 'seed');
  range(width, 64, 3840, 'width');
  range(height, 64, 3840, 'height');
  range(score.transpose ?? 0, -12, 12, 'transpose');
  if (width%2 || height%2 || RATE%fps || width*height > 3840*2160) throw Error('Unsupported output format');
  for (const [group,fields] of Object.entries(controls)) {
    const values = score[group] === undefined ? {} : score[group];
    if (!values || typeof values !== 'object' || Array.isArray(values)) throw Error('Invalid '+group);
    for (const [k,v] of Object.entries(values)) {
      if (!Object.hasOwn(fields,k)) throw Error('Unknown control '+k);
      range(v, fields[k][0], fields[k][1], k, false);
    }
  }
  const frames = Math.round(bars*4*60*fps/bpm);
  if (frames > fps*180) throw Error('Score longer than 180 seconds');
  if (!Array.isArray(anchors) || anchors.length >= bars*4) throw Error('Invalid anchors');
  const hop = RATE/fps, samples = frames*hop;
  const points = [[0,0]];
  for (const point of [...anchors,{beat:bars*4,frame:frames}]) {
    const [b,s] = points.at(-1);
    range(point.beat,b+1,bars*4,'anchor beat');
    range(point.frame,s/hop+1,frames,'anchor frame');
    const span = (point.frame*hop-s)/(point.beat-b);
    if (span < RATE/6 || span > RATE*2) throw Error('Extreme tempo change');
    points.push([point.beat,point.frame*hop]);
  }
  // Piecewise linear tempo map. Absolute positions avoid cumulative drift.
  function project(v,k) {
    let lo = 0, hi = points.length-1;
    while (hi-lo>1) {
      const m = (lo+hi)>>1;
      if (points[m][k] > v) hi=m; else lo=m;
    }
    const a=points[lo], b=points[hi];
    return a[1-k]+(v-a[k])*(b[1-k]-a[1-k])/(b[k]-a[k]);
  }
  const exact = beat => anchors.length ? project(beat,0) : beat*60*RATE/bpm;
  const at = beat => Math.round(exact(beat));
  const frame = beat => Math.round(exact(beat)/hop);
  const beatAt = sample => anchors.length ? project(sample,1) : sample*bpm/(60*RATE);
  // Channel envelopes use the same sample clock as the beat map. Clamp
  // beyond the end points and interpolate between keys even on random seeks.
  const automation = {};
  const {rides = {}} = score;
  if (!rides || typeof rides !== 'object' || Array.isArray(rides)) throw Error('Invalid rides');
  for (const [channel,keys] of Object.entries(rides)) {
    if (!Object.hasOwn(controls.mix, channel) || !Array.isArray(keys) || !keys.length || keys.length>4096)
      throw Error('Invalid fader lane');
    let prev = -1;
    const points = keys.map(row => {
      if (!Array.isArray(row) || row.length !== 2) throw Error('Expected [beat,level]');
      range(row[0],0,bars*4,'fader beat',false);
      range(row[1],0,1,'fader level',false);
      const sample = Math.min(samples,at(row[0]));
      if (sample <= prev) throw Error('Fader keys must advance');
      prev = sample;
      return [sample,row[1]];
    });
    automation[channel] = sample => {
      if (sample <= points[0][0]) return points[0][1];
      if (sample >= points.at(-1)[0]) return points.at(-1)[1];
      let a=0, b=points.length-1;
      while (b-a>1) {
        const m=(a+b)>>1;
        if (sample < points[m][0]) b=m; else a=m;
      }
      const [x,u]=points[a], [y,v]=points[b];
      return u+(v-u)*(sample-x)/(y-x);
    };
  }
  if (score.notes !== undefined) {
    if (!Array.isArray(score.notes) || score.notes.length>bars*64) throw Error('Invalid notes');
    for (const row of score.notes) {
      if (!Array.isArray(row) || ![3,4].includes(row.length)) throw Error('Expected [beat,note,gain,pan?]');
      range(row[0],0,bars*4-0.0001,'beat',false);
      if (at(row[0]) >= samples) throw Error('Note outside film');
      range(row[1],24,96,'MIDI');
      range(row[2],0,1,'velocity',false);
      range(row[3] ?? 0,-1,1,'pan',false);
    }
  }
  if (!Array.isArray(cues) || cues[0]?.beat !== 0) throw Error('Start cues on beat zero');
  const cuts = cues.map(({beat, palette, layers, fade = 0}, i) => {
    range(beat, 0, bars*4-1, 'cue beat');
    if (frame(beat) >= frames) throw Error('Cue outside film');
    if (i && frame(beat) <= frame(cues[i-1].beat)) throw Error('Cues must advance');
    range(fade, 0, (cues[i+1]?.beat ?? bars*4)-beat, 'fade', false);
    if (!Array.isArray(palette) || palette.length !== 4 || !palette.every(c => typeof c === 'string' && /^#[0-9a-f]{6}$/i.test(c)))
      throw Error('Provide four RGB colours per cue');
    if (!Array.isArray(layers) || layers.length > 12) throw Error('Invalid layers');
    for (const layer of layers) {
      if (!['coil','weave','lattice','meter','dial','pads','fader'].includes(layer.kind)) throw Error('Unknown layer');
      if (layer.param !== undefined) {
        const [group,key,...extra] = layer.param.split('.');
        if (extra.length || !Object.hasOwn(controls,group) || !Object.hasOwn(controls[group],key))
          throw Error('Unknown parameter');
      }
      for (const key of ['x','y']) range(layer[key] ?? 0.5, -1, 2, key, false);
      range(layer.scale ?? 1, 0.01, 4, 'scale', false);
      range(layer.opacity ?? 1, 0, 1, 'opacity', false);
      range(layer.spin ?? 0, -4, 4, 'spin', false);
      range(layer.gain ?? 1, 0, 4, 'gain', false);
      if (layer.bind !== undefined && (!Array.isArray(layer.bind) || layer.bind.length !== 4 ||
        layer.bind.some(k => !lanes.includes(k) && !buses.includes(k)))) throw Error('Invalid audio binding');
    }
    return {beat, frame:frame(beat), sample:at(beat)};
  });
  const result={score,frames,samples,cues:cuts,at,frame,beatAt,exact,automation};
  result.performance=compile(result);
  return result;
}

// Analyse the actual stereo master, including imported music. Independent
// channels retain anti-phase material. Three filters feed fast attacks and
// slower releases. The final two buses are percussive flux and full-band RMS.
function analyse(plan, pcm) {
  const {frames, samples, score:{fps}} = plan;
  if (pcm.length !== 2*samples) throw Error('PCM length does not match score');
  const low = [0,0], top = [0,0], prev = [0,0,0,0,0];
  const a = 1-Math.exp(-2*Math.PI*155/RATE), b = 1-Math.exp(-2*Math.PI*3200/RATE);
  const release = Math.exp(-1/(0.115*fps)), hop = RATE/fps;
  let peak = 0, last = 0;
  const signals = [];
  for (let frame = 0; frame < frames; frame++) {
    const energy = [0,0,0,0,0];
    for (let i = frame*hop*2; i < (frame+1)*hop*2; i++) {
      const x = pcm[i], ch = i & 1;
      peak = Math.max(peak, Math.abs(x));
      low[ch] += a*(x-low[ch]);
      top[ch] += b*(x-top[ch]);
      energy[0] += low[ch]**2;
      energy[1] += (top[ch]-low[ch])**2;
      energy[2] += (x-top[ch])**2;
      energy[4] += x*x;
    }
    const raw = energy.map((x,k) => Math.sqrt(x/(hop*2))*[2.65,4.1,10,0,2.4][k]);
    const now = raw[0] + 0.65*raw[1] + raw[2];
    raw[3] = 1.1 * Math.max(0, now-last);
    last = now;
    signals.push(raw.map((v,k) => {
      prev[k] = Math.min(1, Math.max(v, prev[k]*release));
      return Math.round(prev[k]*10000)/10000;
    }));
  }
  if (!Number.isFinite(peak)) throw Error('Nonfinite PCM');
  return {signals, peak};
}

module.exports = {plan, analyse, lanes};
