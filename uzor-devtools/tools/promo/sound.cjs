// Offline stereo instruments. All times are computed from absolute beat positions.
'use strict';
const RATE = 48000, TAU = 2 * Math.PI;
const names = ['drums', 'bass', 'chords', 'lead', 'fx'];
const buses = [...names, 'reduction'];
// [minimum, maximum, initial]. The control API and the dials share these ranges.
const controls = {
  mix:Object.fromEntries(names.map(k => [k,[0,2,1]])),
  tone:{fm:[0,0.65,0.18],decay:[2,18,6.5],drive:[0.3,3,1],kickHz:[32,90,48],
    detune:[0,2,1],echo:[0,0.72,0.32],duck:[0,1,0.68],tuning:[-50,50,0]},
  compressor:{threshold:[-48,0,-12],ratio:[1,16,1],attack:[0.1,100,12],
    release:[10,800,110],makeup:[-12,9,0]},
};
function settings(score,group) {
  return Object.fromEntries(Object.entries(controls[group]).map(([k,v])=>[k,score[group]?.[k] ?? v[2]]));
}
const clamp = x => Math.max(0, Math.min(1, x));
const hz = note => 440 * 2 ** ((note - 69) / 12);
const wave = cycles => Math.sin(TAU * cycles);

function generator(seed) {
  let x = seed >>> 0;
  return () => {
    x = (Math.imul(x, 1664525) + 1013904223) >>> 0;
    return x / 4294967296;
  };
}

// Stereo colour stage. Split into complementary bands, shape saturation,
// process mid/side width, then rejoin the ordinary master compressor. Gain
// interpolation follows sample positions, including between video frames.
function amplifier(performance,pcm) {
  const low=[0,0], top=[0,0];
  const l=1-Math.exp(-TAU*200/RATE),h=1-Math.exp(-TAU*3400/RATE);
  const db=v=>10**(v/20);
  let wet=Number(performance.stateAt(0).power);
  const keys=Object.keys(performance.ramps);
  const stops=new Set(performance.states.map(s=>s.sample));
  for(const k of keys)for(const [x] of performance.ramps[k])stops.add(x);
  stops.add(pcm.length/2);
  const sorted=[...stops].sort((a,b)=>a-b);
  for(let j=1;j<sorted.length;j++){
    const from=sorted[j-1],until=sorted[j];
    const a=performance.amp(from),b=performance.amp(until);
    const enabled=Number(performance.stateAt(from).power);
    for(let i=from;i<until;i++){
      const u=(i-from)/(until-from);
      const input=db(a.input+(b.input-a.input)*u);
      const bass=db(a.bass+(b.bass-a.bass)*u),mid=db(a.mid+(b.mid-a.mid)*u);
      const treble=db(a.treble+(b.treble-a.treble)*u);
      const drive=a.drive+(b.drive-a.drive)*u,width=a.width+(b.width-a.width)*u;
      const output=db(a.output+(b.output-a.output)*u);
      const left=pcm[2*i], right=pcm[2*i+1];
      for(let ch=0;ch<2;ch++){
        const x=pcm[2*i+ch]*input;
        low[ch]+=l*(x-low[ch]);top[ch]+=h*(x-top[ch]);
        const y=bass*low[ch]+mid*(top[ch]-low[ch])+treble*(x-top[ch]);
        pcm[2*i+ch]=(1-drive)*y+drive*Math.tanh(y*(1+4*drive))/(1+1.6*drive);
      }
      const centre=(pcm[2*i]+pcm[2*i+1])/2,side=(pcm[2*i]-pcm[2*i+1])*width/2;
      wet+=(enabled-wet)*0.007;
      pcm[2*i]=left+wet*((centre+side)*output-left);
      pcm[2*i+1]=right+wet*((centre-side)*output-right);
    }
  }
}

// Peak detector and gain are shared by both channels. Reduction is metered
// before makeup gain and the output soft clipper, in positive dB per frame.
function processMix(p, stems, solo) {
  const {samples, score, frames} = p;
  const gain = settings(score,'mix'), comp = settings(score,'compressor');
  const master = new Float32Array(samples*2);
  const hop = RATE/score.fps;
  const levels = Array.from({length:frames},()=>buses.map(()=>0));
  for (const [index,k] of names.entries()) {
    if (solo && solo !== k) continue;
    const channel = stems[k];
    const ride = p.automation[k];
    const line = p.performance?.faders[k];
    let a=line?.[0], b=line?.[1], point=1;
    for (let i=0; i<samples; i++) {
      if(b && i>=b[0]){a=b;b=line[++point];}
      const trim=b?a[1]+(b[1]-a[1])*(i-a[0])/(b[0]-a[0]):a?.[1]??1;
      const g = gain[k] * (ride ? ride(i) : 1) * trim;
      const l = channel[2*i]*g, r = channel[2*i+1]*g;
      master[2*i] += l;
      master[2*i+1] += r;
      levels[Math.floor(i/hop)][index] += (l*l+r*r)/(2*hop);
    }
  }
  if(p.performance)amplifier(p.performance,master);
  const reduction = new Float32Array(frames);
  const attack = 1-Math.exp(-1000/(RATE*comp.attack));
  const release = 1-Math.exp(-1000/(RATE*comp.release));
  const slope = 1-1/comp.ratio;
  let envelope = 0;
  for (let i=0; i<samples; i++) {
    const x = Math.max(Math.abs(master[2*i]),Math.abs(master[2*i+1]));
    const target = slope*Math.max(0,20*Math.log10(x+1e-12)-comp.threshold);
    envelope += (target-envelope)*(target>envelope ? attack : release);
    const frame = Math.floor(i/hop);
    reduction[frame] = Math.max(reduction[frame],envelope);
    const g = 1.21*10**((comp.makeup-envelope)/20);
    for (let ch=0; ch<2; ch++) master[2*i+ch] = 0.74*Math.tanh(g*master[2*i+ch]);
  }
  // Meter each post-fader part before the linked compressor. Give the
  // detector its own lane so a widget can show how hard it is working.
  for (const [frame,row] of levels.entries()) {
    for (let k=0;k<names.length;k++) row[k]=+clamp(Math.sqrt(row[k])*3.5).toFixed(4);
    row[names.length]=+clamp(reduction[frame]/12).toFixed(4);
  }
  return {master,reduction,levels};
}

function sequence(p) {
  const {samples,score,at,beatAt} = p;
  const {bars, seed} = score;
  const tone = settings(score,'tone');
  const transpose = (score.transpose ?? 0) + tone.tuning / 100;
  const notes = [];
  const span = (beat,beats) => (at(beat+beats)-at(beat))/RATE;
  let rand = generator(seed);
  const stems = Object.fromEntries(names.map(k => [k, new Float32Array(samples * 2)]));
  const {drums, bass, chords, lead, fx} = stems;
  function play(bus, beat, seconds, gain, pan, voice) {
    const start = at(beat);
    const length = Math.min(samples - start, Math.round(seconds * RATE));
    const l = gain * Math.sqrt(1 - pan), r = gain * Math.sqrt(1 + pan);
    for (let i = Math.max(0, -start); i < length; i++) {
      const t = i / RATE;
      const v = voice(t, i) * Math.min(1, i / 56, (length - i) / 300);
      const at = 2 * (start + i);
      bus[at] += v * l;
      bus[at + 1] += v * r;
    }
  }
  function kick(b, v) {
    play(drums, b, 0.39, v, 0, t =>
      Math.tanh(1.7 * wave(tone.kickHz*t + 2.45*(1-Math.exp(-62*t)))) * Math.exp(-10*t)
      + 0.18 * (rand()-0.5) * Math.exp(-380*t));
  }
  function clap(b, v) {
    let a = 0;
    play(drums, b, 0.24, v, 0.05, t => {
      const n = 2 * rand() - 1;
      a += 0.33 * (n - a);
      const snap = t < 0.024 ? Math.exp(-260*(t % 0.008)) : Math.exp(-21*(t-0.024));
      return (0.25 * wave(176*t+0.12*(1-Math.exp(-96*t))) * Math.exp(-26*t)
        + snap * (n - a + 0.4*a));
    });
  }
  function hat(b, v, open) {
    let last = 0;
    play(drums, b, open ? 0.21 : 0.064, v, rand() * 0.9 - 0.45, t => {
      const z = rand() - 0.5;
      const hi = z - last;
      last = z;
      return (hi + 0.32*wave(t*7450)*wave(t*2877)) * Math.exp(-(open ? 24 : 96)*t);
    });
  }
  function sub(b, note, beats, v) {
    const f = hz(note + transpose), d = span(b,beats);
    play(bass, b, d, v, 0, t => {
      const x = t*f + 0.032*(1-Math.exp(-55*t));
      const body = wave(x) + 0.38 * wave(2*x) + Math.exp(-13*t) * (0.34*wave(3*x)+0.13*wave(6*x));
      return Math.tanh(body*tone.drive) * Math.min(1,t*120,(d-t)*32) * Math.exp(-1.6*t);
    });
  }
  function keys(b, notes, beats, v) {
    const duration = span(b,beats);
    notes.forEach((note, i) => {
      const f = hz(note + transpose);
      for (const sign of [-1, 1]) {
        const freq = f * (1 + sign * (0.0016 + i*0.00029)*tone.detune);
        play(chords, b + i*0.012, duration, v, sign * 0.72, t => {
          const x = freq*t + 0.004*wave(t*2.7 + i/7);
          const env = (1-Math.exp(-t*16)) * Math.exp(-t*1.25) * clamp((duration-t)*4);
          return env * (wave(x) + 0.32*wave(2*x) + 0.17*wave(3*x) + 0.07*wave(5*x));
        });
      }
    });
  }
  function pluck(b, note, v, pan) {
    notes.push([b,note,v,pan]);
  }
  function voice([b,note,v,pan=0]) {
    const f = hz(note + transpose);
    play(lead, b, 0.78, v, pan, t => {
      const x = t*f;
      const z = wave(x+tone.fm*wave(2.003*x)*Math.exp(-12*t));
      return (z + 0.18*wave(2.01*x) + 0.09*wave(3*x)) * Math.exp(-tone.decay*t)
        * (1-Math.exp(-440*t));
    });
  }
  function lift(b, duration) {
    const d = span(b-duration,duration);
    let lp = 0;
    play(fx, b-duration, d, 0.23, -0.12, t => {
      const u = t/d;
      lp += (0.04+0.33*u*u) * (rand()*2 - 1 - lp);
      return u*u * (lp + 0.19*wave(220*t+190*t*u));
    });
    let smooth = 0;
    play(fx, b, 1.4, 0.18, 0.2, t => {
      smooth += 0.26 * (2*rand() - 1 - smooth);
      return smooth * Math.exp(-3.8*t);
    });
  }

  // Bass, upper voicing, four related answers. The last bar returns home.
  const harmony = [
    [30, [54,57,61,68], [73,76,80,85]],
    [38, [54,57,61,64], [73,76,81,78]],
    [33, [52,59,61,64], [71,73,76,81]],
    [28, [52,56,59,66], [71,76,78,80]],
  ];
  const phrase = [[0,2],[0.75,1],[1.5,0],[2.5,1],[3.25,2],[3.5,3]];
  const variation = rand() > 0.5;
  for (let bar = 0; bar < bars; bar++) {
    const b = bar*4, part = bar%16, ending = bar === bars-1 && bars > 1;
    const [root, chord, melody] = harmony[ending ? 0 : bar%4];
    const quiet = part === 8 || part === 9;
    const build = part === 10;
    const pickup = part === 0;
    const full = !quiet && !build && !pickup;
    if ([1,4,8,11,14].includes(part) || ending) lift(b, build || ending ? 1 : 1.75);
    if (ending) {
      if(!p.performance)kick(b, 0.83);
      keys(b, chord, 4, 0.11);
      sub(b, root, 2.25, 0.39);
      [73,80,85].forEach((n, i) => pluck(b+i*0.25, n, 0.19, (i-1)*0.32));
      continue;
    }
    keys(b, chord, quiet ? 4.65 : 3.8, quiet ? 0.102 : 0.078);
    if (full || build) keys(b+2.5, chord, 1.7, 0.05);
    if(!p.performance)for (let i = 0; i < 4; i++) {
      if ((full && !(part === 7 && i === 3)) || (pickup && i%2 === 0) || (build && i < 3)) {
        kick(b+i, pickup ? 0.59 : 0.82);
      }
      if (i%2 && !quiet) clap(b+i+0.009, full ? 0.31 : 0.2);
      if (full || build || part === 9) hat(b+i+0.5, full ? 0.18 : 0.09, i%2 === 0);
      if (full && part > 1) {
        hat(b+i+0.269, 0.07, false);
        if (rand() > 0.22) hat(b+i+0.765, 0.09, false);
      }
    }
    if (!p.performance && (build || part === 3 || part === 14)) {
      for (let j = 0; j < 4; j++) clap(b+3+j/4, 0.085 + j*0.035);
    }
    if (quiet) sub(b, root, 3.35, 0.29);
    else {
      for (const [at, len, up] of [[0.38,0.54,0],[1.25,0.41,0],[1.77,0.2,12],
          [2.4,0.5,0],[3.25,0.42,0],[3.75,0.19,7]]) {
        if ((build || pickup) && up) continue;
        sub(b+at, root+up, len, up ? 0.29 : 0.5);
      }
    }
    const answer = [[0.25,2],[0.5,3],[1.5,1],[2,2],[2.75,0],[3.5,1]];
    for (const [at, idx] of (bar%4 === 3 || bar === 12 ? answer : phrase)) {
      if ((quiet || pickup) && at%1 === 0.5) continue;
      if (build && at >= 2.5) break;
      const n = melody[variation && bar%2 && idx === 3 ? 1 : idx];
      pluck(b+at, n - (quiet || part <= 2 || part === 7 ? 12 : 0), (at === 0 ? 0.21 : 0.14),
        0.37 * wave(at/4 + bar*0.25));
    }
    if (part >= 11 || part === 6) {
      for (let i = 0; i < 8; i++) {
        pluck(b+i/2+0.26, chord[(i*3+bar)%4]+12, 0.072, (i%2 ? 0.6 : -0.6));
      }
    }
  }

  // Independent random stream per pad. Muting a hit must not change the
  // texture of later hits or the other instruments.
  if(p.performance) p.performance.hits.forEach((row,i)=>{
    const beat=i/4;
    row.forEach((v,k)=>{
      if(!v)return;
      const accent=v===2?1.22:1;
      rand=generator(seed ^ Math.imul(i*4+k+1,0x9e3779b1));
      if(k===0)kick(beat,0.70*accent);
      if(k===1)clap(beat,0.29*accent);
      if(k===2)hat(beat,0.13*accent,v===2);
      if(k===3){
        const f=hz(harmony[Math.floor(beat/4)%4][1][i%4]+12+transpose);
        play(drums,beat,0.39,0.13*accent,i%2?0.46:-0.46,
          t=>wave(f*t+0.20*wave(f*2.7*t)*Math.exp(-34*t))*Math.exp(-12*t));
      }
    });
  });
  const melody = score.notes ?? notes.sort((a,b) => a[0]-b[0]);
  melody.forEach(voice);
  // Place each echo on the beat grid without resampling the pitched voices.
  for (const [bus, delay, amount] of [[lead, 0.75, tone.echo],[chords, 0.51, 0.21],[fx, 0.35, 0.26]]) {
    for (let i=at(delay); i<samples; i++) {
      const past = at(beatAt(i)-delay);
      if (past < 0) continue;
      bus[i*2] += amount*bus[past*2+1];
      bus[i*2+1] += amount*bus[past*2];
    }
  }
  for (let i = 0; i < samples; i++) {
    const beat = beatAt(i);
    const part = Math.floor(beat/4)%16;
    const fade = clamp((samples-i)/(samples-at(bars*4-1.5)));
    for (const key of names) {
      const bus = stems[key];
      const duck = key === 'chords' && part !== 8 && part !== 9 ?
        1 - tone.duck * Math.exp(-7*(beat%1)) : 1;
      bus[i*2] *= duck * fade;
      bus[i*2+1] *= duck * fade;
    }
  }
  return {stems,notes:melody};
}

function compose(p) {
  const result = sequence(p);
  return {...result,...processMix(p,result.stems)};
}

module.exports = {compose, sequence, processMix, names, buses, controls, settings, RATE};
