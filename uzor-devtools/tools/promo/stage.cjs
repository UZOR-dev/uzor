'use strict';
const {createCanvas} = require('@napi-rs/canvas');
const {controls, RATE, buses} = require('./sound.cjs');
const {lanes} = require('./clock.cjs');
const {draw} = require('../../../uzor/js/performance-paint.cjs');
require('../../../uzor-anim-js/js/instruments.js');

const rgb = str => parseInt(str.slice(1),16);

function glow(ctx, x, y, radius, color) {
  const g = ctx.createRadialGradient(x, y, 0, x, y, radius);
  g.addColorStop(0, color+'57');
  g.addColorStop(1, color+'00');
  ctx.fillStyle = g;
  ctx.fillRect(x-radius,y-radius,2*radius,2*radius);
}

// The compositor owns time and scene changes. Every widget receives just
// the same AnimParams as an embedded Uzor view. Rendering is random-access.
function stage(plan, signals, levels) {
  const {score, cues} = plan;
  if (!levels && score.cues.some(c=>c.layers.some(l=>l.bind?.some(k=>buses.includes(k)))))
    throw Error('Stem and compression meters need a synthesized score');
  const {width:w, height:h, seed, fps} = score;
  const out = createCanvas(w,h), blend = createCanvas(w,h);
  const target = out.getContext('2d'), other = blend.getContext('2d');
  function paint(c, index, frame) {
    const {palette, layers} = score.cues[index];
    const t = frame/fps;
    const values = signals[frame];
    c.fillStyle = palette[0];
    c.fillRect(0,0,w,h);
    glow(c, w*(0.2+0.12*Math.cos(t*0.41)), h*(-0.15+0.07*values[0]), w*0.54, palette[1]);
    glow(c, w*(0.88+0.08*Math.sin(t*0.56)), h*(1.12-0.09*values[1]), w*0.48, palette[2]);
    for (const layer of layers) {
      const {x=0.5,y=0.5,scale=1,opacity=1,bind=lanes.slice(0,4),gain=1,spin=0} = layer;
      const size = Math.min(w,h)*scale;
      const inputs = bind.map(key => {
        const i = lanes.indexOf(key);
        const v = i<0 ? levels[frame][buses.indexOf(key)] : values[i];
        return Math.min(1,v*gain);
      });
      if (layer.kind === 'pads') inputs[0] = (plan.beatAt(frame*RATE/fps)%4)/4;
      if (layer.param) {
        const [group,key] = layer.param.split('.');
        const [lo,hi,initial] = controls[group][key];
        inputs[0] = ((score[group]?.[key] ?? initial)-lo)/(hi-lo);
        if (group === 'mix' && plan.automation[key]) inputs[0] *= plan.automation[key](frame*RATE/fps);
        if (group === 'mix' && plan.performance)inputs[0]*=plan.performance.at(frame).faders[key];
      }
      inputs.push(rgb(palette[2]), rgb(palette[3]), opacity, t*spin);
      c.save();
      c.translate(w*x-size/2,h*y-size/2);
      globalThis.uzorAnims[layer.kind](c,t,{w:size,h:size,seed,mouse:null,args:inputs});
      c.restore();
    }
  }
  function render(frame,media,liveState) {
    if (!Number.isInteger(frame) || frame < 0 || frame >= plan.frames) throw Error('Frame outside score');
    const index = cues.findLastIndex(cue => cue.frame <= frame);
    const age = frame-cues[index].frame;
    const span = plan.frame(cues[index].beat+(score.cues[index].fade || 0))-cues[index].frame;
    if (index && age < span) {
      paint(target,index-1,frame);
      paint(other,index,frame);
      const u = age/span;
      target.globalAlpha = u*u*(3-2*u);
      target.drawImage(blend,0,0);
      target.globalAlpha = 1;
    } else {
      paint(target,index,frame);
    }
    if(plan.performance){
      render.state=liveState || plan.performance.at(frame);
      render.state.sideMeters=render.state.background==='clear' && !render.state.objects.length &&
        !score.cues[index].layers.some(l=>['meter','pads','fader','dial'].includes(l.kind));
      render.targets=draw(target,w,h,render.state,levels?.[frame]??buses.map(()=>0),signals[frame],media,
        {cues,frames:plan.frames,levels,signals});
    }
    return out;
  }
  return render;
}
module.exports = {stage};
